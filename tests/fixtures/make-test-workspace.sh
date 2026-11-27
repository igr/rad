#!/bin/sh
# Creates a disposable RAD data directory with an old-format workspace file (RAD moves it into
# projects.json on the first start) that holds the Git review fixtures and the Java/Kotlin fixtures. Usage:
#   tests/fixtures/make-test-workspace.sh <empty-dir>
#   RAD_DATA_DIR=<empty-dir>/data ./target/release/rad
set -eu
TARGET=${1:?target directory required}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$TARGET"
TARGET=$(cd "$TARGET" && pwd -P)
"$ROOT/tests/fixtures/make-git-fixture.sh" "$TARGET/fx" >/dev/null
mkdir -p "$TARGET/plain folder"
printf 'A folder without Git.\n' > "$TARGET/plain folder/readme.txt"
python3 -I - "$TARGET" "$ROOT" <<'EOF'
import json, os, sys, uuid
target, root = sys.argv[1], sys.argv[2]
fx = os.path.join(target, "fx")
def project(name, path, launch=()):
    return {"id": str(uuid.uuid4()), "name": name, "root": path, "launch_configs": list(launch)}
claude = {"id": str(uuid.uuid4()), "name": "Claude", "executable": "claude", "args": []}
projects = [
    project("repo", f"{fx}/repo", [claude]),
    project("repo-linked", f"{fx}/repo-linked"),
    project("unborn", f"{fx}/unborn"),
    project("conflict", f"{fx}/conflict"),
    project("plain folder", f"{target}/plain folder"),
    project("repo/src (subdir)", f"{fx}/repo/src"),
    project("java-maven", f"{root}/tests/fixtures/java-maven"),
    project("kotlin-gradle", f"{root}/tests/fixtures/kotlin-gradle"),
    project("mixed-java-kotlin", f"{root}/tests/fixtures/mixed-java-kotlin"),
    project("branch", f"{fx}/branch"),
]
data = os.path.join(target, "data")
os.makedirs(os.path.join(data, "workspaces"), exist_ok=True)
wid = str(uuid.uuid4())
ws = {"schema_version": 1, "id": wid, "name": "Fixture Workspace", "projects": projects,
      "ui": {"active_view": "browse", "selected_project": projects[6]["id"]}}
json.dump(ws, open(os.path.join(data, "workspaces", f"{wid}.json"), "w"), indent=2)
json.dump({"schema_version": 1, "last_workspace": wid}, open(os.path.join(data, "app-state.json"), "w"))
kotlin = os.path.join(root, ".tools/kotlin-lsp/271.2085.0/bin/intellij-server")
config = {"schema_version": 1, "language_servers": {
    "java": {"command": "jdtls", "args": []},
    "kotlin": {"command": kotlin if os.path.exists(kotlin) else "kotlin-lsp", "args": []}}}
json.dump(config, open(os.path.join(data, "config.json"), "w"), indent=2)
print(data)
EOF
