#!/usr/bin/env python3
"""Probe a language server over stdio (stdlib only).

Starts the server, sends initialize, waits until the build import settles,
opens the files it needs, then runs the requested operations in order and
prints one compact JSON object per line on stdout.

Positions use LSP rules: 0-based line, UTF-16 code-unit character.
  FILE:LINE:CHAR      explicit position
  FILE@TEXT           start of the first occurrence of TEXT in FILE
  FILE@TEXT#N         start of the N-th occurrence (1-based)
  FILE@TEXT+K         ... moved right by K UTF-16 units (combine as TEXT#N+K)
FILE is relative to --root unless it is absolute.

Operations (repeatable, run in the given order):
  --symbols FILE      textDocument/documentSymbol
  --def LOC           textDocument/definition (non-file targets are fetched)
  --refs LOC          textDocument/references (includeDeclaration=true)
  --content URI       fetch a virtual document with every known method
  --request METHOD JSON   send any request and print the result

Example (JDT LS 1.63 needs Java 25; see docs/lsp-track-b.md):
  python3 scripts/lsp_probe.py --root tests/fixtures/java-maven --report-writes \\
    --def 'app/src/main/java/com/example/app/App.java@greet(' \\
    -- env JAVA_HOME="$(/usr/libexec/java_home -v 25)" jdtls \\
       --jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false \\
       -configuration /tmp/jdtls/config -data /tmp/jdtls/data/java-maven

Server stdout is used only for the protocol. Server stderr, a full JSONL
message trace and window/logMessage output go to --log-dir.
Exit code: 0 all operations returned results, 1 some returned nothing,
2 the server failed to start or initialize.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from pathlib import Path
from urllib.parse import unquote, urlparse

SYMBOL_KINDS = {
    1: "File", 2: "Module", 3: "Namespace", 4: "Package", 5: "Class", 6: "Method",
    7: "Property", 8: "Field", 9: "Constructor", 10: "Enum", 11: "Interface",
    12: "Function", 13: "Variable", 14: "Constant", 15: "String", 16: "Number",
    17: "Boolean", 18: "Array", 19: "Object", 20: "Key", 21: "Null",
    22: "EnumMember", 23: "Struct", 24: "Event", 25: "Operator", 26: "TypeParameter",
}
LINE_BREAK = re.compile(r"\r\n|\r|\n")
IDENT = re.compile(r"[\w$]")

# JDT reads generatesMetadataFilesAtProjectRoot only as a JVM system property
# (-Djava.import.generatesMetadataFilesAtProjectRoot=false); the setting alone has no effect.
# autobuild=false stops JDT from writing class files into the project's target/ or bin/.
JDT_SETTINGS = {
    "java": {
        "autobuild": {"enabled": False},
        "import": {
            "generatesMetadataFilesAtProjectRoot": False,
            "maven": {"enabled": True},
            "gradle": {"enabled": True, "wrapper": {"enabled": True}},
        },
        "maven": {"downloadSources": True},
        "eclipse": {"downloadSources": True},
        "configuration": {"updateBuildConfiguration": "automatic"},
    }
}
JDT_EXTENDED_CAPS = {
    "classFileContentsSupport": True,
    "shouldLanguageServerExitOnShutdown": True,
}


def emit(obj):
    print(json.dumps(obj, ensure_ascii=False, separators=(",", ":")), flush=True)


def ms_since(t):
    return int((time.monotonic() - t) * 1000)


def load_json_arg(value):
    if value is None:
        return None
    if value.startswith("@"):
        return json.loads(Path(value[1:]).read_text(encoding="utf-8"))
    return json.loads(value)


def set_dotted(target, dotted, raw):
    try:
        value = json.loads(raw)
    except ValueError:
        value = raw
    keys = dotted.split(".")
    for key in keys[:-1]:
        target = target.setdefault(key, {})
    target[keys[-1]] = value


def get_dotted(source, dotted):
    if not dotted:
        return source
    for key in dotted.split("."):
        if not isinstance(source, dict) or key not in source:
            return None
        source = source[key]
    return source


# ---------- text and position helpers ----------

def read_text(path):
    # Bytes, not text mode: text mode would turn CRLF into LF.
    return Path(path).read_bytes().decode("utf-8")


def split_lines(text):
    return LINE_BREAK.split(text)


def utf16_len(s):
    return len(s.encode("utf-16-le")) // 2


def utf16_to_index(line, character):
    units = 0
    for i, ch in enumerate(line):
        if units >= character:
            return i
        units += 2 if ord(ch) > 0xFFFF else 1
    return len(line)


def slice_range(text, rng, limit=80):
    lines = split_lines(text)
    sl, sc = rng["start"]["line"], rng["start"]["character"]
    el, ec = rng["end"]["line"], rng["end"]["character"]
    if sl >= len(lines):
        return None
    line = lines[sl]
    start = utf16_to_index(line, sc)
    if el == sl:
        piece = line[start:utf16_to_index(line, ec)]
    else:
        piece = line[start:] + "⏎"
    return piece if len(piece) <= limit else piece[:limit] + "…"


def token_at(text, line_no, character):
    lines = split_lines(text)
    if line_no >= len(lines):
        return None
    line = lines[line_no]
    i = utf16_to_index(line, character)
    a, b = i, i
    while a > 0 and IDENT.match(line[a - 1]):
        a -= 1
    while b < len(line) and IDENT.match(line[b]):
        b += 1
    return line[a:b]


def uri_to_path(uri):
    parsed = urlparse(uri)
    return Path(unquote(parsed.path)) if parsed.scheme == "file" else None


def fmt_range(rng):
    s, e = rng["start"], rng["end"]
    return f'{s["line"]}:{s["character"]}-{e["line"]}:{e["character"]}'


# ---------- JSON-RPC over stdio ----------

class Server:
    def __init__(self, cmd, cwd, log_dir, root_uri, settings, root_name):
        self.log_dir = log_dir
        self.root_uri = root_uri
        self.root_name = root_name
        self.settings = settings
        self.trace_file = open(log_dir / "trace.jsonl", "w", encoding="utf-8")
        self.messages_file = open(log_dir / "messages.log", "w", encoding="utf-8")
        self.stderr_file = open(log_dir / "server.stderr.log", "wb")
        self.t0 = time.monotonic()
        self.proc = subprocess.Popen(
            cmd, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=self.stderr_file,
        )
        self.write_lock = threading.Lock()
        self.cv = threading.Condition()
        self.next_id = 0
        self.responses = {}
        self.eof = False
        self.active_tokens = {}
        self.progress_log = []
        self.last_progress = time.monotonic()
        self.status_log = []
        self.ready_marker = None
        self.diagnostics = {}
        self.server_requests = {}
        self.stdout_junk = []
        threading.Thread(target=self._read_loop, daemon=True).start()

    def _trace(self, direction, msg):
        rec = {"t": ms_since(self.t0), "dir": direction, "msg": msg}
        self.trace_file.write(json.dumps(rec, ensure_ascii=False) + "\n")
        self.trace_file.flush()

    def _send(self, msg):
        body = json.dumps(msg, ensure_ascii=False).encode("utf-8")
        self._trace("out", msg)
        with self.write_lock:
            try:
                self.proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
                self.proc.stdin.flush()
            except (BrokenPipeError, OSError):
                pass

    def _read_loop(self):
        out = self.proc.stdout
        try:
            while True:
                length = None
                while True:
                    line = out.readline()
                    if not line:
                        raise EOFError
                    stripped = line.rstrip(b"\r\n")
                    if not stripped:
                        if length is not None:
                            break
                        continue
                    name, sep, value = stripped.decode("utf-8", "replace").partition(":")
                    key = name.strip().lower()
                    if sep and key == "content-length":
                        length = int(value.strip())
                    elif not (sep and key == "content-type"):
                        self.stdout_junk.append(stripped[:200].decode("utf-8", "replace"))
                body = b""
                while len(body) < length:
                    chunk = out.read(length - len(body))
                    if not chunk:
                        raise EOFError
                    body += chunk
                msg = json.loads(body.decode("utf-8"))
                self._trace("in", msg)
                self._dispatch(msg)
        except (EOFError, ValueError, OSError):
            with self.cv:
                self.eof = True
                self.cv.notify_all()

    def _dispatch(self, msg):
        if "method" in msg and "id" in msg:
            self._answer(msg)
        elif "id" in msg:
            with self.cv:
                self.responses[msg["id"]] = msg
                self.cv.notify_all()
        else:
            self._notification(msg["method"], msg.get("params"))

    def _answer(self, msg):
        method, params = msg["method"], msg.get("params") or {}
        with self.cv:
            self.server_requests[method] = self.server_requests.get(method, 0) + 1
        result, error = None, None
        if method == "workspace/configuration":
            result = [get_dotted(self.settings, item.get("section")) for item in params.get("items", [])]
        elif method == "workspace/workspaceFolders":
            result = [{"uri": self.root_uri, "name": self.root_name}]
        elif method == "workspace/applyEdit":
            result = {"applied": False, "failureReason": "read-only client"}
        elif method == "window/showDocument":
            result = {"success": False}
        elif method in ("client/registerCapability", "client/unregisterCapability",
                        "window/workDoneProgress/create", "window/showMessageRequest") \
                or method.endswith("/refresh"):
            result = None
        else:
            error = {"code": -32601, "message": f"unsupported by probe: {method}"}
        reply = {"jsonrpc": "2.0", "id": msg["id"]}
        if error:
            reply["error"] = error
        else:
            reply["result"] = result
        self._send(reply)

    def _notification(self, method, params):
        params = params or {}
        with self.cv:
            if method == "$/progress":
                key = json.dumps(params.get("token"))
                value = params.get("value") or {}
                kind = value.get("kind")
                if kind == "begin":
                    self.active_tokens[key] = (value.get("title"), time.monotonic())
                elif kind == "end":
                    title, started = self.active_tokens.pop(key, (None, time.monotonic()))
                    self.progress_log.append({"title": title, "ms": int((time.monotonic() - started) * 1000),
                                              "end": value.get("message")})
                self.last_progress = time.monotonic()
            elif method == "language/status":
                self.status_log.append(f'{params.get("type")}: {params.get("message")}')
                self.last_progress = time.monotonic()
                if params.get("type") == "ServiceReady":
                    self.ready_marker = "language/status ServiceReady"
            elif method == "intellij/workspaceImportState":
                self.status_log.append(f'workspaceImportState: {params.get("phase")}')
                self.last_progress = time.monotonic()
                self.ready_marker = f'intellij/workspaceImportState {params.get("phase")}'
            elif method == "textDocument/publishDiagnostics":
                self.diagnostics[params.get("uri")] = params.get("diagnostics", [])
            elif method in ("window/logMessage", "window/showMessage"):
                self.messages_file.write(f'[{ms_since(self.t0)}ms] {method} type={params.get("type")} {params.get("message")}\n')
                self.messages_file.flush()
            self.cv.notify_all()

    def notify(self, method, params):
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def request(self, method, params, timeout):
        with self.cv:
            self.next_id += 1
            rid = self.next_id
        self._send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})
        deadline = time.monotonic() + timeout
        with self.cv:
            while rid not in self.responses:
                left = deadline - time.monotonic()
                if self.eof:
                    return {"error": {"message": "server exited"}}
                if left <= 0:
                    break
                self.cv.wait(left)
            msg = self.responses.pop(rid, None)
        if msg is None:
            self.notify("$/cancelRequest", {"id": rid})
            return {"error": {"message": f"timeout after {timeout}s"}}
        return msg

    def wait_ready(self, marker_expected, timeout, quiet, poll_request=None):
        deadline = time.monotonic() + timeout
        next_poll = time.monotonic() + 20
        while True:
            with self.cv:
                now = time.monotonic()
                if self.eof:
                    return "server exited"
                idle = now - self.last_progress
                marker_ok = self.ready_marker is not None or not marker_expected
                if marker_ok and not self.active_tokens and idle >= quiet:
                    return self.ready_marker or f"no progress for {quiet}s"
                if now >= deadline:
                    return "timeout"
                self.cv.wait(0.25)
            if poll_request and self.ready_marker is None and time.monotonic() >= next_poll:
                next_poll = time.monotonic() + 2
                reply = self.request(poll_request, {}, 10)
                phase = (reply.get("result") or {}).get("phase")
                if phase and phase != "IN_PROGRESS":
                    with self.cv:
                        self.ready_marker = f"{poll_request} request {phase}"

    def rss_kb(self):
        try:
            out = subprocess.run(["ps", "-A", "-o", "pid=,ppid=,rss="], capture_output=True, text=True).stdout
        except OSError:
            return None, None
        rows = [tuple(int(x) for x in line.split()) for line in out.splitlines() if line.strip()]
        rss = {pid: kb for pid, _, kb in rows}
        children = {}
        for pid, ppid, _ in rows:
            children.setdefault(ppid, []).append(pid)
        total, stack = 0, [self.proc.pid]
        while stack:
            pid = stack.pop()
            total += rss.get(pid, 0)
            stack.extend(children.get(pid, []))
        return rss.get(self.proc.pid), total

    def shutdown(self):
        t = time.monotonic()
        if self.proc.poll() is None:
            self.request("shutdown", None, 20)
            self.notify("exit", None)
            try:
                self.proc.wait(15)
            except subprocess.TimeoutExpired:
                self.proc.terminate()
                try:
                    self.proc.wait(10)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait()
        self.trace_file.close()
        self.messages_file.close()
        self.stderr_file.close()
        return ms_since(t), self.proc.returncode


# ---------- probe ----------

class OrderedOp(argparse.Action):
    def __call__(self, parser, namespace, values, option_string=None):
        ops = getattr(namespace, "ops", None) or []
        ops.append((self.dest, values))
        namespace.ops = ops


def snapshot(root):
    result = {}
    for dirpath, _, filenames in os.walk(root):
        for name in filenames:
            path = Path(dirpath) / name
            try:
                st = path.lstat()
            except OSError:
                continue
            result[str(path.relative_to(root))] = (st.st_size, st.st_mtime_ns)
    return result


def summarize_writes(before, after):
    added = sorted(set(after) - set(before))
    removed = sorted(set(before) - set(after))
    changed = sorted(p for p in set(before) & set(after) if before[p] != after[p])

    def group(paths):
        if len(paths) <= 25:
            return paths
        counts = {}
        for p in paths:
            key = "/".join(Path(p).parts[:3])
            counts[key] = counts.get(key, 0) + 1
        return [f"{k}/** ({n} files)" for k, n in sorted(counts.items())]

    return {"added": group(added), "changed": group(changed), "removed": group(removed)}


class Probe:
    def __init__(self, args, server, root):
        self.args = args
        self.server = server
        self.root = root
        self.opened = {}
        self.content_cache = {}
        self.empty_ops = 0

    def path_of(self, file):
        path = Path(file)
        return (path if path.is_absolute() else self.root / path).resolve()

    def short_uri(self, uri):
        prefix = self.server.root_uri + "/"
        return "$ROOT/" + uri[len(prefix):] if uri.startswith(prefix) else uri

    def open(self, path):
        uri = path.as_uri()
        if uri not in self.opened:
            text = read_text(path)
            lang = {".java": "java", ".kt": "kotlin", ".kts": "kotlin"}.get(path.suffix, "plaintext")
            self.server.notify("textDocument/didOpen", {"textDocument": {
                "uri": uri, "languageId": lang, "version": 1, "text": text}})
            self.opened[uri] = text
        return uri, self.opened[uri]

    def parse_loc(self, loc):
        m = re.match(r"^(?P<file>.+):(?P<line>\d+):(?P<char>\d+)$", loc)
        if m:
            path = self.path_of(m["file"])
            return path, int(m["line"]), int(m["char"])
        file, sep, rest = loc.partition("@")
        if not sep:
            raise SystemExit(f"bad position: {loc}")
        m = re.match(r"^(?P<text>.+?)(?:#(?P<n>\d+))?(?:\+(?P<k>\d+))?$", rest)
        path = self.path_of(file)
        text = read_text(path)
        index = -1
        for _ in range(int(m["n"] or 1)):
            index = text.find(m["text"], index + 1)
            if index < 0:
                raise SystemExit(f"text not found: {loc}")
        line_start, line_no = 0, 0
        for brk in LINE_BREAK.finditer(text, 0, index):
            line_start, line_no = brk.end(), line_no + 1
        return path, line_no, utf16_len(text[line_start:index]) + int(m["k"] or 0)

    def call(self, method, params):
        attempts, started = 0, time.monotonic()
        while True:
            attempts += 1
            t = time.monotonic()
            reply = self.server.request(method, params, self.args.request_timeout)
            result = reply.get("result")
            if "error" in reply or result or attempts > self.args.retries:
                break
            time.sleep(self.args.retry_delay)
        return reply, attempts, ms_since(t), ms_since(started)

    def text_for(self, uri, rng):
        path = uri_to_path(uri)
        if path is not None:
            try:
                return slice_range(read_text(path), rng)
            except (OSError, UnicodeDecodeError):
                return None
        content = self.fetch_content(uri)
        for attempt in content:
            if attempt.get("text") is not None:
                return slice_range(attempt["text"], rng)
        return None

    def fetch_content(self, uri):
        if uri in self.content_cache:
            return self.content_cache[uri]
        attempts = []
        scheme = urlparse(uri).scheme

        def run(method, params, pick):
            t = time.monotonic()
            reply = self.server.request(method, params, self.args.request_timeout)
            entry = {"method": method, "ms": ms_since(t)}
            if "error" in reply:
                entry["error"] = reply["error"].get("message")
            else:
                entry["text"] = pick(reply.get("result"))
            attempts.append(entry)

        run("workspace/textDocumentContent", {"uri": uri},
            lambda r: r.get("text") if isinstance(r, dict) else None)
        if scheme == "jdt":
            run("java/classFileContents", {"uri": uri}, lambda r: r if isinstance(r, str) else None)
        if scheme in ("jar", "jrt"):
            run("workspace/executeCommand", {"command": "decompile", "arguments": [uri]},
                lambda r: r.get("code") if isinstance(r, dict) else None)
        if scheme == "jar" and "!/" in uri:
            # jar:file:///a.jar!/x (common) or jar:///a.jar!/x (Kotlin LSP)
            jar, _, entry_name = uri[len("jar:"):].partition("!/")
            jar_path = uri_to_path(jar if jar.startswith("file:") else "file:" + jar)
            entry = {"method": "read jar entry"}
            try:
                with zipfile.ZipFile(jar_path) as zf:
                    entry["text"] = zf.read(unquote(entry_name)).decode("utf-8")
            except Exception as exc:
                entry["error"] = f"{type(exc).__name__}: {exc}"
            attempts.append(entry)
        self.content_cache[uri] = attempts
        return attempts

    def describe_content(self, uri):
        out = []
        for a in self.fetch_content(uri):
            item = {"method": a["method"]}
            if "ms" in a:
                item["ms"] = a["ms"]
            if a.get("error"):
                item["error"] = a["error"]
            elif a.get("text"):
                text = a["text"]
                item["chars"] = len(text)
                item["first_line"] = split_lines(text)[0][:100]
            else:
                item["result"] = "empty"
            out.append(item)
        return out

    def locations(self, result):
        if result is None:
            return []
        items = result if isinstance(result, list) else [result]
        out = []
        for item in items:
            uri = item.get("targetUri") or item.get("uri")
            rng = item.get("targetSelectionRange") or item.get("range")
            entry = {"uri": self.short_uri(uri), "range": fmt_range(rng), "text": self.text_for(uri, rng)}
            if "targetUri" in item:
                entry["link"] = True
            out.append(entry)
        return out

    def symbol_lines(self, symbols, text, depth=0):
        lines = []
        for sym in symbols:
            kind = SYMBOL_KINDS.get(sym.get("kind"), sym.get("kind"))
            if "selectionRange" in sym:
                rng = sym["selectionRange"]
                sel = slice_range(text, rng)
                line = f'{"  " * depth}{kind} {sym["name"]} @{rng["start"]["line"]}:{rng["start"]["character"]}'
                if not sel or not sym["name"].startswith(sel):
                    line += f" !selection={sel!r}"
                lines.append(line)
                lines.extend(self.symbol_lines(sym.get("children") or [], text, depth + 1))
            else:
                rng = sym["location"]["range"]
                lines.append(f'{kind} {sym["name"]} @{rng["start"]["line"]}:{rng["start"]["character"]}'
                             f' container={sym.get("containerName")}')
        return lines

    def run(self, kind, value):
        if kind == "symbols":
            path = self.path_of(value)
            uri, text = self.open(path)
            reply, attempts, ms, total = self.call("textDocument/documentSymbol", {"textDocument": {"uri": uri}})
            result = reply.get("result") or []
            record = {"op": "documentSymbol", "file": str(path.relative_to(self.root)) if path.is_relative_to(self.root) else str(path),
                      "ms": ms, "attempts": attempts, "count": len(result),
                      "shape": "DocumentSymbol" if result and "selectionRange" in result[0] else
                      ("SymbolInformation" if result else None),
                      "symbols": self.symbol_lines(result, text)}
        elif kind in ("definition", "references"):
            path, line, char = self.parse_loc(value)
            uri, text = self.open(path)
            params = {"textDocument": {"uri": uri}, "position": {"line": line, "character": char}}
            if kind == "references":
                params["context"] = {"includeDeclaration": True}
            reply, attempts, ms, total = self.call(f"textDocument/{kind}", params)
            result = reply.get("result")
            record = {"op": kind, "at": f"{path.name}:{line}:{char}", "token": token_at(text, line, char),
                      "ms": ms, "attempts": attempts, "total_ms": total}
            locs = self.locations(result)
            record["count"] = len(locs)
            record["result"] = locs
            if kind == "definition":
                items = result if isinstance(result, list) else [result]
                for loc, item in zip(locs, items):
                    if not loc["uri"].startswith(("$ROOT/", "file:")):
                        loc["content"] = self.describe_content(item.get("targetUri") or item.get("uri"))
        elif kind == "content":
            record = {"op": "content", "uri": value, "attempts": self.describe_content(value)}
            ok = any("chars" in a for a in record["attempts"])
            self.empty_ops += 0 if ok else 1
            emit(record)
            return
        elif kind == "request":
            method, params = value
            t = time.monotonic()
            reply = self.server.request(method, json.loads(params), self.args.request_timeout)
            text = json.dumps(reply.get("result", reply.get("error")), ensure_ascii=False)
            record = {"op": "request", "method": method, "ms": ms_since(t),
                      "result": text if len(text) <= 400 else text[:400] + "…"}
            emit(record)
            return
        if "error" in reply:
            record["error"] = reply["error"]
        if not record.get("count"):
            self.empty_ops += 1
        if self.args.full:
            record["raw"] = reply.get("result")
        emit(record)

    def diagnostics_summary(self):
        summary = {}
        for uri in self.opened:
            diags = self.server.diagnostics.get(uri)
            if diags is None:
                continue
            errors = [d for d in diags if d.get("severity", 1) == 1]
            summary[self.short_uri(uri)] = {
                "errors": len(errors), "total": len(diags),
                "first_errors": [f'{d["range"]["start"]["line"]}:{d["range"]["start"]["character"]} {d.get("message", "")[:120]}'
                                 for d in errors[:3]]}
        return summary


def capability_summary(caps):
    keys = sorted(k for k, v in caps.items() if v not in (None, False) and k != "experimental")
    out = {"provides": keys, "positionEncoding": caps.get("positionEncoding")}
    ws = caps.get("workspace") or {}
    if "textDocumentContent" in ws:
        out["workspace.textDocumentContent"] = ws["textDocumentContent"]
    if caps.get("experimental"):
        out["experimental"] = caps["experimental"]
    commands = (caps.get("executeCommandProvider") or {}).get("commands")
    if commands:
        out["commands"] = len(commands)
        out["has_decompile_command"] = "decompile" in commands
    return out


def stderr_summary(path):
    try:
        lines = path.read_bytes().decode("utf-8", "replace").splitlines()
    except OSError:
        return {}
    hits = [l for l in lines if re.search(r"\b(ERROR|SEVERE|Exception|FATAL)\b", l)]
    return {"lines": len(lines), "error_lines": len(hits), "first_errors": [h[:200] for h in hits[:5]],
            "tail": [l[:200] for l in lines[-3:]]}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--root", required=True, help="workspace root (rootUri and the only workspace folder)")
    parser.add_argument("--preset", choices=["auto", "jdtls", "kotlin", "generic"], default="auto",
                        help="default init options and readiness rules (auto: from the server command)")
    parser.add_argument("--init-options", help="initializationOptions as JSON or @file (replaces the preset)")
    parser.add_argument("--settings", help="settings as JSON or @file (replaces the preset)")
    parser.add_argument("--set", action="append", default=[], metavar="KEY=VALUE",
                        help="change one settings value, dotted key, JSON value (repeatable)")
    parser.add_argument("--set-init", action="append", default=[], metavar="KEY=VALUE",
                        help="change one initializationOptions value (repeatable)")
    parser.add_argument("--log-dir", help="where stderr, trace and messages go (default: new temp dir)")
    parser.add_argument("--server-cwd", help="server working directory (default: --log-dir)")
    parser.add_argument("--ready-timeout", type=float, default=300)
    parser.add_argument("--quiet", type=float, default=3, help="seconds without progress before ready")
    parser.add_argument("--request-timeout", type=float, default=120)
    parser.add_argument("--retries", type=int, default=5, help="retries for empty results")
    parser.add_argument("--retry-delay", type=float, default=2)
    parser.add_argument("--pull-diagnostics", action="store_true", help="advertise pull diagnostics")
    parser.add_argument("--report-writes", action="store_true",
                        help="list files added/changed/removed under --root while the server ran")
    parser.add_argument("--full", action="store_true", help="also print raw results")
    parser.add_argument("--symbols", action=OrderedOp, metavar="FILE")
    parser.add_argument("--def", dest="definition", action=OrderedOp, metavar="LOC")
    parser.add_argument("--refs", dest="references", action=OrderedOp, metavar="LOC")
    parser.add_argument("--content", action=OrderedOp, metavar="URI")
    parser.add_argument("--request", action=OrderedOp, nargs=2, metavar=("METHOD", "JSON"))
    parser.add_argument("command", nargs=argparse.REMAINDER, help="-- server command and arguments")
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("server command missing (put it after --)")
    ops = getattr(args, "ops", None) or []

    root = Path(args.root).resolve()
    root_uri = root.as_uri()
    log_dir = Path(args.log_dir).resolve() if args.log_dir else Path(tempfile.mkdtemp(prefix="lsp-probe-"))
    log_dir.mkdir(parents=True, exist_ok=True)
    preset = args.preset
    if preset == "auto":
        joined = " ".join(command)
        preset = "jdtls" if "jdtls" in joined or "jdt.ls" in joined else \
            "kotlin" if "intellij-server" in joined or "kotlin" in joined else "generic"

    settings = load_json_arg(args.settings)
    if settings is None:
        settings = json.loads(json.dumps(JDT_SETTINGS)) if preset == "jdtls" else {}
    for item in args.set:
        key, _, value = item.partition("=")
        set_dotted(settings, key, value)
    init_options = load_json_arg(args.init_options)
    if init_options is None:
        init_options = {"bundles": [], "workspaceFolders": [root_uri], "settings": settings,
                        "extendedClientCapabilities": dict(JDT_EXTENDED_CAPS)} if preset == "jdtls" else {}
    for item in args.set_init:
        key, _, value = item.partition("=")
        set_dotted(init_options, key, value)

    capabilities = {
        "general": {"positionEncodings": ["utf-16"]},
        "workspace": {"configuration": True, "workspaceFolders": True,
                      "didChangeConfiguration": {"dynamicRegistration": False}},
        "textDocument": {
            "synchronization": {"dynamicRegistration": False, "didSave": False},
            "documentSymbol": {"hierarchicalDocumentSymbolSupport": True,
                               "symbolKind": {"valueSet": list(range(1, 27))}},
            "definition": {"linkSupport": True},
            "references": {},
            "publishDiagnostics": {},
        },
        "window": {"workDoneProgress": True, "showDocument": {"support": False}},
    }
    if args.pull_diagnostics:
        capabilities["textDocument"]["diagnostic"] = {}

    if os.sep in command[0] and not os.path.isabs(command[0]):
        command[0] = str(Path(command[0]).resolve())  # the server runs in another cwd
    before = snapshot(root) if args.report_writes else None
    try:
        server = Server(command, args.server_cwd or str(log_dir), log_dir, root_uri, settings, root.name)
    except OSError as exc:
        emit({"event": "start-failed", "command": command, "error": str(exc)})
        return 2
    emit({"event": "start", "pid": server.proc.pid, "preset": preset, "command": command,
          "root": str(root), "log_dir": str(log_dir)})

    reply = server.request("initialize", {
        "processId": os.getpid(),
        "clientInfo": {"name": "rad-lsp-probe", "version": "1"},
        "rootUri": root_uri, "rootPath": str(root),
        "workspaceFolders": [{"uri": root_uri, "name": root.name}],
        "capabilities": capabilities, "initializationOptions": init_options,
        "locale": "en", "trace": "off",
    }, args.ready_timeout)
    if "result" not in reply:
        emit({"event": "initialize-failed", "ms": ms_since(server.t0), "reply": reply,
              "stderr": stderr_summary(log_dir / "server.stderr.log")})
        server.shutdown()
        emit({"event": "stderr", **stderr_summary(log_dir / "server.stderr.log")})
        return 2
    result = reply["result"]
    emit({"event": "initialized", "ms": ms_since(server.t0), "serverInfo": result.get("serverInfo"),
          **capability_summary(result.get("capabilities") or {})})
    server.notify("initialized", {})
    if settings:
        server.notify("workspace/didChangeConfiguration", {"settings": settings})

    reason = server.wait_ready(marker_expected=preset in ("jdtls", "kotlin"), timeout=args.ready_timeout,
                               quiet=args.quiet,
                               poll_request="intellij/workspaceImportState" if preset == "kotlin" else None)
    with server.cv:
        progress = [f'{p["title"]} {p["ms"]}ms' + (f' ({p["end"]})' if p.get("end") else "")
                    for p in server.progress_log]
        statuses = list(server.status_log)
    emit({"event": "ready", "ms": ms_since(server.t0), "reason": reason, "progress": progress[-15:],
          "status": statuses[-10:], "server_requests": dict(server.server_requests)})
    if reason in ("server exited",):
        server.shutdown()
        emit({"event": "stderr", **stderr_summary(log_dir / "server.stderr.log")})
        return 2

    probe = Probe(args, server, root)
    for kind, value in ops:
        probe.run(kind, value)

    if args.pull_diagnostics:
        for uri in list(probe.opened):
            reply = server.request("textDocument/diagnostic", {"textDocument": {"uri": uri}}, args.request_timeout)
            items = (reply.get("result") or {}).get("items")
            if items is not None:
                server.diagnostics[uri] = items
    else:
        time.sleep(1)
    rss, rss_tree = server.rss_kb()
    emit({"event": "end", "ms": ms_since(server.t0), "rss_mb": rss and rss // 1024,
          "rss_tree_mb": rss_tree and rss_tree // 1024, "diagnostics": probe.diagnostics_summary(),
          "stdout_junk": server.stdout_junk[:5]})
    shutdown_ms, code = server.shutdown()
    emit({"event": "shutdown", "ms": shutdown_ms, "exit_code": code})
    emit({"event": "stderr", **stderr_summary(log_dir / "server.stderr.log")})
    if before is not None:
        emit({"event": "writes-under-root", **summarize_writes(before, snapshot(root))})
    return 1 if probe.empty_ops else 0


if __name__ == "__main__":
    sys.exit(main())
