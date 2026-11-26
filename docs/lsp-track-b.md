# Track B: Java and Kotlin language servers (M1 proof)

Tested on 2026-11-26. macOS 27.2.1, arm64 (Apple M4 Max).
All results come from real server responses, recorded with `scripts/lsp_probe.py`.
Positions are LSP positions: 0-based line, UTF-16 character.
"Text" is the source that the returned range covers. The probe cuts it from the target file with UTF-16 offsets.

## 1 Result

- **JDT LS 1.63.0 on `java-maven`: all checks pass.** Outline, cross-module definition and references, a module path with a space, a dependency definition into a `jdt://` virtual source plus its text, emoji, non-ASCII and CRLF.
- **Kotlin LSP 271.2085.0 on `kotlin-gradle`: all checks pass.** Outline, cross-module extension function, the correct overload for each call, references and emoji.
- **Mixed project:** Kotlin to Java works with the Kotlin LSP. Java to Kotlin definition fails with both servers. Find References on a Kotlin symbol works only from a Kotlin position, with the Kotlin LSP.
- **Writes into projects:** these settings keep JDT metadata and class files out of the project: `-Djava.import.generatesMetadataFilesAtProjectRoot=false` (JVM property) and `java.autobuild.enabled=false`. Both servers create `<root>/.gradle/` when they import a Gradle build. No tested option prevents this.

## 2 Versions

| Item | Version | Notes |
| --- | --- | --- |
| JDT LS | 1.63.0 (Homebrew `jdtls`) | Bundle `org.eclipse.jdt.ls.core_1.63.0.202610191322.jar`. `serverInfo.version` is `1.63.0-SNAPSHOT`. Install: `/opt/homebrew/Cellar/jdtls/1.63.0/libexec` |
| JDK that runs JDT LS | Temurin 25.0.2 | Java 21 fails (see 8.1) |
| Kotlin LSP | 271.2085.0 (`--version`: `271.2085.0-EAP`, project status Alpha) | GitHub release `kotlin-lsp/v271.2085.0`, 2026-11-12, latest on 2026-11-26 |
| Kotlin LSP archive | `kotlin-server-271.2085.0-aarch64.sit` (zip), 364 MB | SHA-256 `2d22388f58be6f4dfa7a8f18c1e231871164dcacc16e407559029d7232816b4a` (the official `.sha256` file matches) |
| JDK that runs Kotlin LSP | Bundled JBR 25.0.4.1 (`minRequiredJavaVersion: 25`) | No separate JDK is necessary |
| JDK for Kotlin LSP Gradle import | `JAVA_HOME` = Temurin 21.0.10 | Log: `Gradle Tooling API will use JAVA_HOME=…temurin-21.0.10…` |
| JDK for JDT Gradle import | JDT's own runtime (Temurin 25.0.2) | A Gradle daemon on JDK 25 was started |
| Maven | 3.9.16 on Temurin 21.0.10 | |
| Gradle | 9.7.1 (wrapper, with `distributionSha256Sum=acd53f1e…d20a`) | Wrapper generated with Homebrew `gradle` 9.7.1 |
| Kotlin Gradle plugin | 2.4.21 | |
| commons-lang3 | 3.20.0 | Sources jar was already in `~/.m2` |
| Python (probe) | 3.14.7, stdlib only | |

## 3 How to start the servers

`$STATE` is any writable directory outside the user's project. Use one data directory per build root.

### 3.1 JDT LS

Homebrew wrapper (verified):

```sh
JAVA_HOME="$(/usr/libexec/java_home -v 25)" /opt/homebrew/bin/jdtls \
  --jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false \
  -configuration "$STATE/jdtls-1.63.0/config" \
  -data "$STATE/jdtls-data/<build-root-id>"
```

Direct `java` launch, the same arguments that `libexec/bin/jdtls.py` builds (verified). Prefer this from a Finder-launched app. The wrapper is a `#!/usr/bin/env python3` script, and it takes `JAVA_HOME` from the environment.

```sh
JDTLS=/opt/homebrew/Cellar/jdtls/1.63.0/libexec
"$JAVA25_HOME/bin/java" \
  -Declipse.application=org.eclipse.jdt.ls.core.id1 -Dosgi.bundles.defaultStartLevel=4 \
  -Declipse.product=org.eclipse.jdt.ls.core.product -Dosgi.checkConfiguration=true \
  -Dosgi.sharedConfiguration.area="$JDTLS/config_mac" -Dosgi.sharedConfiguration.area.readOnly=true \
  -Dosgi.configuration.cascaded=true \
  -Djdk.xml.maxGeneralEntitySizeLimit=0 -Djdk.xml.totalEntitySizeLimit=0 \
  -Djava.import.generatesMetadataFilesAtProjectRoot=false \
  -Xms1G --add-modules=ALL-SYSTEM \
  --add-opens java.base/java.util=ALL-UNNAMED --add-opens java.base/java.lang=ALL-UNNAMED \
  -jar "$JDTLS/plugins/org.eclipse.equinox.launcher_1.8.0.v20260804-1928.jar" \
  -configuration "$STATE/jdtls-1.63.0/config" -data "$STATE/jdtls-data/<build-root-id>"
```

`initializationOptions` (the probe's `jdtls` preset):

```json
{
  "bundles": [],
  "workspaceFolders": ["file:///…/<build-root>"],
  "settings": {"java": {
    "autobuild": {"enabled": false},
    "import": {"generatesMetadataFilesAtProjectRoot": false,
               "maven": {"enabled": true},
               "gradle": {"enabled": true, "wrapper": {"enabled": true}}},
    "maven": {"downloadSources": true},
    "eclipse": {"downloadSources": true},
    "configuration": {"updateBuildConfiguration": "automatic"}
  }},
  "extendedClientCapabilities": {"classFileContentsSupport": true,
                                 "shouldLanguageServerExitOnShutdown": true}
}
```

The probe sends the same `settings` again with `workspace/didChangeConfiguration` after `initialized`.
Ready signal: the `language/status` notification with `type: "ServiceReady"`.

### 3.2 Kotlin LSP

```sh
scripts/bootstrap-kotlin-lsp.sh    # once; pinned, verifies SHA-256, does nothing if already installed
.tools/kotlin-lsp/271.2085.0/bin/intellij-server --stdio --system-path="$STATE/kotlin-lsp/<build-root-id>"
```

`initializationOptions`: `{"indexDir": "$STATE/kotlin-lsp-index/<build-root-id>"}`.
`indexDir` is a field of the server's `InitializeOptions`. It moves the index database (about 310 MB for each fixture) out of `~/Library/Caches/JetBrains/IntelliJServer/workspaces/<hash>/` (verified). Other fields include `defaultSdk`, `buildTools`, `projects` (per project: `type`, `path`, `java-home`, `offline`, `downloadAdditionalArtifacts`, `skipGenerateSources`) and `skipMavenGenerateSources`. These were not tested.

Ready signal: the notification `intellij/workspaceImportState` `{phase: FINISHED|FAILED|CANCELLED, folders: [{folderUri, tool, status}]}`. The request `intellij/workspaceImportState` with params `{}` returns the same phase. Note: a server that has just started answers `FINISHED` until its import starts. The server also sends `$/progress` ("Importing", "Indexing"), `intellij/importLog` and `intellij/workspaceImportStatus`.

EULA: the standalone archive started and answered without `--eula`. `--show-eula` prints `Bundle is malformed: EULA.txt is missing.` The log says `License gate: Licensed`. The VS Code extension asks the user to accept a EULA and then passes `--eula <hash>`. Check this again for each new version.

### 3.3 Client side (both servers)

Client capabilities: `general.positionEncodings: ["utf-16"]`, `textDocument.documentSymbol.hierarchicalDocumentSymbolSupport`, `textDocument.definition.linkSupport`, `workspace.configuration`, `workspace.workspaceFolders`, `window.workDoneProgress`. No edit capabilities.
Server-to-client requests seen: only `window/workDoneProgress/create`. The probe also answers `workspace/configuration`, `client/(un)registerCapability`, `workspace/applyEdit` (`applied: false`) and `*/refresh`.
Neither server returns `positionEncoding`, so UTF-16 applies. The emoji checks confirm this in both directions.

## 4 Fixtures

| Fixture | Content |
| --- | --- |
| `tests/fixtures/java-maven/` | Maven reactor: modules `core`, `util lib` (directory name with a space, artifactId `util-lib`) and `app`. Calls: `app` to `core` (`Greeter.greet`), `app` to `util lib` (`TextUtil.joinWords`), `util lib` to `core`. `core` and `app` use commons-lang3 3.20.0 (`StringUtils.capitalize`, `leftPad`). `App.java` line 10 has `"héllo 世界"` before `greeter.greet(…)`. Line 11 is `String s = "🚀"; int target = compute();`. Line 12 has 8 rockets before `compute()`. Line 19 declares `/* 🚀 */ static int compute()`. `core/…/CrlfMath.java` has CRLF line endings; `.gitattributes` sets `-text` for it because the global `core.autocrlf=input` would convert it on commit. Maven accepts the module directory with a space. |
| `tests/fixtures/kotlin-gradle/` | Gradle 9.7.1 wrapper, Kotlin DSL, modules `core` and `app`, Kotlin 2.4.21, no toolchain (it uses the JDK that runs Gradle). `fun String.shout()` in `core` is used in `app`. Overloads `area(Double)`, `area(Int, Int)`, `area(Square)` each have a call in `app`. One line has 8 emojis before `.shout()`. |
| `tests/fixtures/mixed-java-kotlin/` | One Gradle module with `src/main/java` and `src/main/kotlin`. `JavaMain` (Java) uses `KotlinService`, `describe()` and `KotlinServiceKt.tripleInKotlin`. `KotlinService.describe` (Kotlin) calls `JavaGreeter.greetFromJava` (Java). **Why Gradle:** Gradle is the usual build for Kotlin and the main import path of the Kotlin LSP. JDT LS also imports Gradle (Buildship), so both servers import the same project. JDT has no Kotlin support with Maven (m2e) or with Gradle, so Maven would not help the Java-to-Kotlin direction. |

Build commands. All gave exit code 0.

```sh
cd tests/fixtures/java-maven && mvn -q package -DskipTests             # first run, online
cd tests/fixtures/java-maven && mvn -q -o clean package -DskipTests    # offline
cd tests/fixtures/kotlin-gradle && ./gradlew build -q && ./gradlew build --offline -q && ./gradlew -q --offline :app:run
cd tests/fixtures/mixed-java-kotlin && ./gradlew build -q && ./gradlew build --offline -q && ./gradlew -q --offline run
```

Each fixture's `.gitignore` covers `target/`, `build/`, `.gradle/` and the IDE metadata files.

## 5 Results: separate Java and Kotlin fixtures

### 5.1 JDT LS on `java-maven`

| Check | Request position | Response (target, range, text) | Result |
| --- | --- | --- | --- |
| Outline | `App.java` | `DocumentSymbol` tree: `Class App @7:13`, `main(String[]) @8:23`, `compute() @19:24` | Pass |
| Outline, CRLF file | `CrlfMath.java` | `CrlfMath @5:19`, `CrlfMath() @6:12`, `triple(int) @9:22`, `twice(int) @13:15`, `add(int, int) @17:15` (correct lines) | Pass |
| Outline, path with space | `util lib/…/TextUtil.java` | `TextUtil @7:19`, `joinWords @11:25`, `politeGreeting @15:25` | Pass |
| Cross-module definition, after non-ASCII text | `App.java:10:61` `greet` | `core/…/Greeter.java` `11:18-11:23` `greet` | Pass |
| Cross-module references | `Greeter.java:11:18` | 5 locations: `App.java 10:61`, `Greeter.java 11:18`, `16:15`, `16:35`, `util%20lib/…/TextUtil.java 16:35` | Pass |
| Emoji before symbol | `App.java:11:38` `compute` (code-point column 37, UTF-8 byte column 40) | `App.java 19:24-19:31` `compute`; the declaration line also has an emoji before the name | Pass |
| 8 emojis before symbol | `App.java:12:61` (code-point column 53, byte column 77) | `App.java 19:24-19:31` `compute` | Pass |
| References after emoji | `App.java:19:24` | `11:38-11:47`, `12:61-12:70` (`compute()`), `19:24-19:31` | Pass |
| Into CRLF file | `App.java:15:31` `triple` | `CrlfMath.java 9:22-9:28` `triple` | Pass |
| Inside CRLF file | `CrlfMath.java:10:26` `twice`; refs `add` at `17:15` | `13:15-13:20` `twice`; refs `10:15`, `17:15` | Pass |
| Path with space | `App.java:14:33` `joinWords` | `$ROOT/util%20lib/src/main/java/com/example/util/TextUtil.java 11:25-11:34` `joinWords` | Pass |
| Dependency definition | `Greeter.java:12:43` `capitalize` | `jdt://contents/commons-lang3-3.20.0.jar/org.apache.commons.lang3/StringUtils.java?=core/…` `528:25-528:35` `capitalize` | Pass |
| Dependency definition from other module | `App.java:13:36` `leftPad` | same jar, query starts with `?=app/`, `5090:25-5090:32` `leftPad` | Pass |
| JDK definition | `App.java:16:19` `println` | `jdt://contents/java.base/java.io/PrintStream.java?=app/…` `1165:16-1165:23` `println` | Pass |

### 5.2 Kotlin LSP on `kotlin-gradle`

| Check | Request position | Response (target, range, text) | Result |
| --- | --- | --- | --- |
| Outline | `Main.kt` | `Function main @7:4` | Pass |
| Outline with overloads | `Geometry.kt` | `Struct Square @2:11` (children `side`, constructor), `Function area` at `@4:4`, `@6:4`, `@8:4` | Pass |
| Extension function, cross-module | `Main.kt:8:20` `shout` | `core/…/StringExt.kt 2:11-2:16` `shout` (LocationLink) | Pass |
| Overload `area(2.0)` | `Main.kt:9:17` | `Geometry.kt 4:4` (`radius: Double`) | Pass |
| Overload `area(3, 4)` | `Main.kt:10:20` | `Geometry.kt 6:4` (`width: Int, height: Int`) | Pass |
| Overload `area(Square(5))` | `Main.kt:11:17` | `Geometry.kt 8:4` (`square: Square`) | Pass |
| 8 emojis before symbol | `Main.kt:12:60` `shout` | `StringExt.kt 2:11-2:16` `shout` | Pass |
| References, extension function | `StringExt.kt:2:11` | 5: `StringExt.kt 2:11`, `4:54`; `Main.kt 5:24` (import), `8:20`, `12:60` | Pass |
| References, one overload only | `Geometry.kt:6:4` | `Geometry.kt 6:4`, `Main.kt 3:24` (import), `Main.kt 10:20`; the other two calls are not included | Pass |
| Stdlib definition | `Main.kt:13:4` `println` | `jar:///…/kotlin-stdlib-2.4.21-sources.jar!/jvmMain/kotlin/io/Console.kt 78:25-78:32` `println` | Pass |

## 6 Results: mixed Java/Kotlin (capability probe)

| Direction | JDT LS | Kotlin LSP |
| --- | --- | --- |
| Java to Kotlin definition (from `JavaMain.java`) | **Fail.** `[]` at `4:36` `KotlinService`, `5:30` `describe`, `6:36` `tripleInKotlin`. Diagnostics: `KotlinService cannot be resolved to a type`, `KotlinServiceKt cannot be resolved`. | **Fail.** `[]` for the same positions. The server does not serve `.java` documents. `documentSymbol` on `JavaMain.java` is also `[]`. |
| Kotlin to Java definition (from `KotlinService.kt`) | Not applicable (JDT does not open `.kt`) | **Pass.** `3:29` `JavaGreeter` gives `JavaGreeter.java 2:19-2:30`. `3:41` `greetFromJava` gives `JavaGreeter.java 6:25-6:38`. |
| References to a Kotlin-declared symbol | **Fail, misleading.** At the Java call site `JavaMain.java:5:30` (`describe`) the result is `JavaMain.java 3:23-3:27`, the name of the enclosing `main` method. | **Pass from Kotlin.** `KotlinService.kt:3:8` `describe` gives the declaration plus `JavaMain.java 5:22-5:38` (`service.describe`). `6:4` `tripleInKotlin` gives the declaration plus `JavaMain.java 6:20-6:50` (`KotlinServiceKt.tripleInKotlin`). |
| References to a Java-declared symbol | **Partial.** `JavaGreeter.java:6:25` gives the declaration and `JavaMain.java 7:66`. The Kotlin call site is missing. | **Pass from Kotlin, fail from Java.** From `KotlinService.kt:3:41`: `JavaGreeter.java 6:25`, `JavaMain.java 7:54-7:79`, `KotlinService.kt 3:41`. From `JavaGreeter.java:6:25`: `[]`. |
| Java to Java (sanity check) | **Pass.** `JavaMain.java:7:66` gives `JavaGreeter.java 6:25-6:38` | Not served |

Conclusion for VCR: use JDT for `.java` documents and the Kotlin LSP for `.kt` documents. Java-to-Kotlin definition is not available from either server. The Kotlin LSP can list Java usages of Kotlin symbols, but only from a Kotlin position. Keep the failing positions in the fixture.

## 7 Virtual and dependency sources

JDT LS 1.63.0:

- `extendedClientCapabilities.classFileContentsSupport: true` is necessary. Without it, definitions into commons-lang3 and the JDK return `[]` (verified).
- The URI is `jdt://contents/<jar>/<package>/<Class>.java?=<project>/<escaped jar path and attributes>%3C<package>%28<Class>.class`. The query includes the importing project (`core` or `app`), so one class has more than one URI. Use the URI as an opaque document identity.
- Both content requests work. The results are identical: 393,277 characters of real source from `commons-lang3-3.20.0-sources.jar`.
  - Standard: `workspace/textDocumentContent` `{uri}` gives `{text}`. If the client does not offer dynamic registration, the InitializeResult declares `workspace.textDocumentContent: {schemes: ["jdt"]}`. Time: 10 ms.
  - Legacy: `java/classFileContents` `{uri}` gives a string. Time: 7 ms.
- JDK classes: `PrintStream.java` source (52,805 characters) came from the GraalVM 21.0.9 JDK. JDT chose this JDK itself from the installed JVMs, for a `release 17` project. Set `java.configuration.runtimes` to make the choice deterministic.
- Not verified: downloading a missing sources jar. The jar was already in `~/.m2`.

Kotlin LSP 271.2085.0:

- Library targets are `jar:///abs/path/x-sources.jar!/entry` (no nested `file:`). The server also declares `jrt` (not tested).
- Content: the standard `workspace/textDocumentContent` (schemes `["jar","jrt"]`), the command `decompile` (`workspace/executeCommand`, arguments `[uri]`, result `{code, language}`), or a direct read of the jar entry. All three gave the same 11,032 characters.

## 8 Gotchas

1. **JDT LS 1.63.0 needs Java 25.** `jdtls.py` only checks for 21 or later. On Java 21 the process exits about 1.2 s after start, before it answers `initialize`. Stderr shows only a warning. The cause is only in `<configuration>/<timestamp>.log`: `Unresolved requirement: Require-Capability: osgi.ee; filter:="(&(osgi.ee=JavaSE)(version=25))"`. Check the runtime version before launch, and show this log after an early exit.
2. **Metadata files.** The LSP setting `java.import.generatesMetadataFilesAtProjectRoot` alone has no effect. `JLSFsUtils` reads only the JVM system property, and its default is `true`. Without the property, JDT wrote 21 files into the fixture: `.project`, `.classpath` and `.settings/*.prefs` in the root, `core`, `app` and `util lib`. With the property, the metadata goes to `<data>/.metadata/.plugins/org.eclipse.core.resources/.projects/<name>/`.
3. **Autobuild writes class files.** With `java.autobuild.enabled` true (the default), JDT rewrote `target/classes/**/*.class` in every module. With `false`, navigation still works and nothing under the project changes.
4. **Wrapper defaults are unsafe.** Without `-configuration`, Equinox writes into the Homebrew install directory `…/jdtls/1.63.0/libexec/configuration/`; other clients already left logs there. Without `-data`, the wrapper uses `~/Library/Caches/jdtls/jdtls-<sha1(basename of cwd)>`, so two projects with the same folder name share one workspace.
5. **JDT does not lock `-data`.** Two instances on the same data directory both started and answered. VCR must hold its own lock for each data directory. The Kotlin LSP does lock: a second server on the same `--system-path` exits in about 0.4 s with `Another language server already uses the instance directory …`.
6. **JDT readiness.** `ServiceReady` arrives about 3 s before the background `Searching...` progress ends. Requests sent directly after `ServiceReady` worked.
7. **Unresolved symbol in JDT.** References at an unresolved name return the enclosing method (section 6). Do not show references as valid when the definition at the same position is empty.
8. **Result shapes.** JDT returns `Location`; the Kotlin LSP returns `LocationLink` (name in `targetSelectionRange`). The Kotlin LSP ranges for Java call sites cover the qualified expression (`service.describe`). Its references include import statements. JDT method names include parameter types (`greet(String)`). The JDT `Package` symbol's selection range covers the whole `package …;` statement. A Kotlin data class has SymbolKind 23 (Struct). The selection range of a primary constructor is its parameter list. Overloads have the same `name`.
9. **Gradle side effects.** Both servers create `<root>/.gradle/` (8 files) when they import a never-built Gradle project; the effect is the same as `./gradlew`. JDT with `java.import.gradle.arguments=--project-cache-dir=<dir>` used the external directory, but still created 7 files in `<root>/.gradle/`. Gradle daemons keep running after the server exits. JDT started a daemon on its own JDK 25 (set `java.import.gradle.java.home` to change it; not tested). The Kotlin LSP used `JAVA_HOME`.
10. **Kotlin LSP files outside the project.** `--system-path` gets `config/`, `system/` and the log `system/log/intellij-server.log`. The index database goes to `~/Library/Caches/JetBrains/IntelliJServer/workspaces/<hash>/` (about 310 MB for each workspace path) unless `indexDir` is set. The server also creates an empty `~/Library/Application Support/JetBrains/IntelliJServer`.
11. **The Kotlin LSP is Alpha, and this build is EAP.** Pin the version, and run the fixtures again before each upgrade.

## 9 Time to ready, memory, logs

Times are from the start of the process. "Ready" is JDT `ServiceReady` or the Kotlin `workspaceImportState FINISHED` notification.

| Run | Condition | `initialize` result | Ready | Progress done |
| --- | --- | --- | --- | --- |
| JDT, java-maven | First launch, new config and data | 9.0 s | 9.8 s | 12.9 s |
| JDT, java-maven | New data, existing config | 3.0 s | 3.8 s | 6.9 s |
| JDT, java-maven | Existing data | 1.6 s | 1.7 s | 4.7 s |
| JDT, mixed (Gradle) | New data, no Gradle daemon on JDK 25 yet | 4.1 s | 16.0 s | 19.1 s |
| JDT, mixed (copy) | New data, daemon running | 2.3 s | 3.5 s | 5.6 s |
| Kotlin, kotlin-gradle | First launch | 5.1 s | 18.1 s | 18.1 s |
| Kotlin, kotlin-gradle (copy) | New workspace | 2.0 s | 12.2 s | 12.2 s |
| Kotlin, kotlin-gradle | Existing workspace | 2.7 s | 4.6 s | 4.6 s |
| Kotlin, mixed | New workspace | 2.7 s | 14.1 s | 14.1 s |

Memory (RSS at the end of a probe run): JDT 1.30 to 1.42 GB on `java-maven` (the launcher sets `-Xms1G`) and 0.40 GB on `mixed`. Kotlin LSP 0.73 to 0.88 GB (`-Xmx2048m` in `intellij-server.vmoptions`).

Logs: there were no error entries in any run, except the deliberate Java 21 test. JDT stderr has 5 `WARNING` lines (incubator module, `sun.misc.Unsafe` from Guice). The JDT log is `<data>/.metadata/.log`, and it had 0 ERROR entries. Kotlin stderr has 4 lines (`IJ_JAVA_OPTIONS=`, config path, system path, log file path). `intellij-server.log` had 0 ERROR or WARN lines. No run sent non-protocol output on stdout.

## 10 Probe usage

`scripts/lsp_probe.py --help` explains the options. The probe prints one JSON object per line: `start`, `initialized` (capability summary), `ready`, one line for each operation, `end` (RSS, diagnostics), `shutdown`, `stderr` and, with `--report-writes`, `writes-under-root`. Server stderr, a full JSONL trace and `window/logMessage` output go to `--log-dir`. Positions are `FILE:LINE:CHAR` or `FILE@TEXT[#N][+K]`. Exit code: 0 if all operations returned results, 1 if one returned nothing, 2 if the server did not start.

```sh
STATE=/tmp/vcr-lsp; J25="$(/usr/libexec/java_home -v 25)"
A=app/src/main/java/com/example/app/App.java; C=core/src/main/java/com/example/core/CrlfMath.java; G=core/src/main/java/com/example/core/Greeter.java
python3 scripts/lsp_probe.py --root tests/fixtures/java-maven --report-writes \
  --symbols "$A" --symbols "$C" --def "$A@greet(" --refs "$G@greet(" \
  --def "$A@compute()" --def "$A@compute()#2" --refs "$A@compute()#3" \
  --def "$A@triple(" --def "$C@twice(value)" --refs "$C@add(int" \
  --def "$A@joinWords(" --def "$G@capitalize(" --def "$A@leftPad(" --def "$A@println" \
  -- env JAVA_HOME="$J25" jdtls --jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false \
     -configuration "$STATE/jdtls/config" -data "$STATE/jdtls/data/java-maven"

M=app/src/main/kotlin/com/example/app/Main.kt; S=core/src/main/kotlin/com/example/core/StringExt.kt; GE=core/src/main/kotlin/com/example/core/Geometry.kt
python3 scripts/lsp_probe.py --root tests/fixtures/kotlin-gradle --report-writes --ready-timeout 600 \
  --set-init indexDir="$STATE/kotlin-index/kotlin-gradle" \
  --symbols "$M" --symbols "$GE" --def "$M@shout()" --def "$M@area(2.0" --def "$M@area(3" \
  --def "$M@area(Square" --def "$M@shout()#2" --refs "$S@shout()" --refs "$GE@area(width" --def "$M@println" \
  -- .tools/kotlin-lsp/271.2085.0/bin/intellij-server --stdio --system-path="$STATE/kotlin/kotlin-gradle"

J=src/main/java/com/example/mixed/JavaMain.java; JG=src/main/java/com/example/mixed/JavaGreeter.java; K=src/main/kotlin/com/example/mixed/KotlinService.kt
python3 scripts/lsp_probe.py --root tests/fixtures/mixed-java-kotlin --retries 2 \
  --def "$J@KotlinService#2" --def "$J@describe" --def "$J@tripleInKotlin" --def "$J@greetFromJava" \
  --refs "$J@describe" --refs "$JG@greetFromJava" \
  -- env JAVA_HOME="$J25" jdtls --jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false \
     -configuration "$STATE/jdtls/config" -data "$STATE/jdtls/data/mixed"
python3 scripts/lsp_probe.py --root tests/fixtures/mixed-java-kotlin --retries 2 --ready-timeout 600 \
  --set-init indexDir="$STATE/kotlin-index/mixed" \
  --def "$K@JavaGreeter" --def "$K@greetFromJava" --refs "$K@greetFromJava" --refs "$JG@greetFromJava" \
  --def "$J@describe" --refs "$K@describe" --refs "$K@tripleInKotlin" \
  -- .tools/kotlin-lsp/271.2085.0/bin/intellij-server --stdio --system-path="$STATE/kotlin/mixed"
```

These four commands were run again as written, with `STATE` in a temporary directory. The first two exit with 0. The two mixed commands exit with 1, because the Java-to-Kotlin positions return nothing (expected, see section 6).

Use `--set KEY=VALUE` to change one JDT setting, for example `--set java.autobuild.enabled=true`. Use `--set-init KEY=VALUE` to change one initialization option, for example `--set-init extendedClientCapabilities.classFileContentsSupport=false`.

## 11 Not verified

- The Kotlin LSP on Maven projects, and `jrt:` targets from Kotlin.
- Download of a missing sources jar by JDT.
- JDT on the Homebrew wrapper's default runtime (Homebrew OpenJDK 27). Other clients on this Mac run jdtls 1.63.0 on it, but this track did not test it.
- `java.import.gradle.java.home`, and Gradle versions that cannot run on JDK 25.
- Long-run safety of two JDT servers on one data directory. A short run showed no errors, but do not rely on it.
- Failed import, server crash and restart, external edits, stale responses and cancellation. These were not part of this track.
