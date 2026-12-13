#!/usr/bin/env python3
"""Exercise the installed protocol in disposable profiles. Never use the caller's accounts."""
from __future__ import annotations

import argparse
import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import queue
import re
import threading
from contextlib import contextmanager, nullcontext
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import urllib.parse


ROOT = Path(__file__).resolve().parents[1]
CREATE = "以后比较方案先给我表格"
QUERY = "比较两种存储方案"
EXPECTED = "比较方案时先给出对比表"


def command(*args, **kwargs):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf-8", **kwargs).strip()


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_for(message, check, seconds=30):
    until = time.monotonic() + seconds
    while not check():
        if time.monotonic() >= until:
            raise TimeoutError(message)
        time.sleep(0.1)


def clean_environment():
    return {name: value for name, value in os.environ.items()
            if not name.startswith(("CLUMSIES_", "DATABASE_URL", "RESEND_API_KEY", "PG", "RUST_LOG"))}


@contextmanager
def identity_provider():
    config = ROOT / "dev" / "oidc" / "config.json"
    instance = command(
        "docker", "run", "-d", "--rm", "-p", "127.0.0.1::8080",
        "--mount", f"type=bind,source={config},target=/app/config.json,readonly",
        "-e", "JSON_CONFIG_PATH=/app/config.json", "-e", "LOG_LEVEL=WARN",
        "-e", "SERVER_PORT=8080", "ghcr.io/navikt/mock-oauth2-server:4.0.0")
    try:
        address = command("docker", "port", instance, "8080/tcp")
        assert address.startswith("127.0.0.1:")
        issuer = f"http://{address}/clumsies"

        def ready():
            try:
                with urllib.request.urlopen(
                        issuer + "/.well-known/openid-configuration", timeout=2) as response:
                    return json.load(response)["issuer"] == issuer
            except (OSError, urllib.error.URLError):
                return False

        wait_for("Test identity provider did not start", ready, seconds=60)
        yield issuer
    finally:
        subprocess.run(["docker", "rm", "-f", instance], check=True, stdout=subprocess.DEVNULL)


@contextmanager
def providers():
    """Loopback-only email capture and GitHub endpoints. No external requests."""
    inbox = queue.Queue()
    authorizations = {}

    class Fixture(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def reply(self, data):
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps(data).encode())

        def do_GET(self):
            uri = urllib.parse.urlsplit(self.path)
            if uri.path == "/user":
                assert self.headers["Authorization"] == "Bearer test-profile"
                return self.reply({"id": 142, "login": "fixture-user"})
            assert uri.path == "/login/oauth/authorize"
            params = urllib.parse.parse_qs(uri.query)
            assert params["client_id"] == ["local"] and params["code_challenge_method"] == ["S256"]
            code = secrets.token_hex(20)
            authorizations[code] = params
            self.send_response(302)
            self.send_header("Location", params["redirect_uri"][0] + "?" + urllib.parse.urlencode({
                "code": code, "state": params["state"][0]}))
            self.end_headers()

        def do_POST(self):
            body = self.rfile.read(int(self.headers["Content-Length"]))
            if self.path == "/emails":
                assert self.headers["Authorization"] == "Bearer local"
                message = json.loads(body)
                code = re.search(r"\b[0-9]{6}\b", message["text"]).group()
                inbox.put((message["to"][0], code))
                return self.reply({"id": secrets.token_hex(16)})
            assert self.path == "/login/oauth/access_token"
            form = urllib.parse.parse_qs(body.decode())
            params = authorizations.pop(form["code"][0])
            assert params["redirect_uri"] == form["redirect_uri"]
            digest = hashlib.sha256(form["code_verifier"][0].encode()).digest()
            assert base64.urlsafe_b64encode(digest).decode().rstrip("=") == params["code_challenge"][0]
            return self.reply({"access_token": "test-profile"})

    with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server.server_port, inbox
        finally:
            server.shutdown()
            thread.join()


@contextmanager
def cloud(binary, home, port_number, issuer=None):
    # Both the database and the server listen only on loopback. No Compose
    # project or existing volume is loaded, even if a developer has a .env.
    secret = secrets.token_urlsafe(28)
    container = command(
        "docker", "run", "-d", "--rm", "-p", "127.0.0.1::5432",
        "--tmpfs", "/var/lib/postgresql/data", "--env", "POSTGRES_PASSWORD",
        "postgres:16-alpine", env={**os.environ, "POSTGRES_PASSWORD": secret})
    try:
        endpoint = command("docker", "port", container, "5432/tcp")
        if not endpoint.startswith("127.0.0.1:"):
            raise RuntimeError("expected a private database endpoint")
        wait_for("PostgreSQL did not start", lambda: subprocess.call(
            ["docker", "exec", container, "pg_isready", "-h", "127.0.0.1", "-U", "postgres"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) == 0)
        address = f"127.0.0.1:{port()}"
        url = f"http://{address}"
        env = {**clean_environment(), "CLUMSIES_SERVER_ADDR": address,
               "DATABASE_URL": f"postgres://postgres:{secret}@{endpoint}/postgres"}
        env.update(CLUMSIES_PUBLIC_ORIGIN=url, CLUMSIES_DEV_MAIL_PORT=str(port_number),
                   CLUMSIES_DEV_GITHUB_PORT=str(port_number))
        if issuer:
            env["CLUMSIES_DEV_GOOGLE_PORT"] = str(urllib.parse.urlsplit(issuer).port)
        with (home / "server.log").open("wb") as log:
            service = subprocess.Popen([binary / "clumsies-server"], env=env,
                                       stdout=log, stderr=log, cwd=home)

            def ready():
                if service.poll() is not None:
                    raise RuntimeError("Isolated server failed to start")
                try:
                    with urllib.request.urlopen(url + "/health", timeout=2) as res:
                        return (json.load(res)["status"] == "ok"
                                and res.headers.get("x-request-id"))
                except (OSError, urllib.error.URLError):
                    return False

            try:
                wait_for("Cloud did not become ready", ready)
                yield url, container
            finally:
                service.terminate()
                try:
                    service.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    service.kill()
                    service.wait()
        logs = (home / "server.log").read_text()
        assert CREATE not in logs and secret not in logs
    finally:
        subprocess.run(["docker", "rm", "-f", container], check=True, stdout=subprocess.DEVNULL)


class Device:
    def __init__(self, binary, path, origin):
        path.mkdir()
        self.path = path
        self.cli = binary / ("clumsies.exe" if os.name == "nt" else "clumsies")
        self.env = {
            **clean_environment(), "HOME": str(path), "CLUMSIES_HOME": str(path / "home"),
            "CLUMSIES_CREDENTIAL_FILE": "1", "CLUMSIES_SERVER_URL": origin,
            "CODEX_HOME": str(path / "codex"), "CLAUDE_CONFIG_DIR": str(path / "claude"),
        }

    def run(self, *args, data=None, error=None):
        if data is not None and not isinstance(data, str):
            data = json.dumps(data, ensure_ascii=False)
        out = subprocess.run(
            [self.cli, "--json", *args], cwd=self.path, env=self.env,
            input=data or "", capture_output=True, text=True, encoding="utf-8", timeout=45)
        if error:
            assert out.returncode and json.loads(out.stderr)["error"]["code"] == error, (
                args, error, out.returncode, out.stderr)
            return None
        if out.returncode:
            raise AssertionError((args, out.returncode, out.stderr))
        return json.loads(out.stdout) if out.stdout.strip() else None

    def event(self, action, session, event, text, *extra, error=None):
        return self.run(action, "--host", "codex", "--session", session, "--event",
                        event, *extra, data=text, error=error)

    def document(self, key):
        return self.run("detail", key)["document"]

    def alter(self, command, key, *args, data=None, error=None):
        return self.run(command, key, self.document(key)["version"], *args,
                        data=data, error=error)

    def sync(self):
        wait_for("Pending changes did not drain", lambda: self.run("sync")["pending"] == 0)

    def mcp(self, authorized):
        config = json.loads((ROOT / "packages/clumsies/mcp.json").read_text())
        srv = config["mcpServers"]["clumsies"]
        assert srv["command"] == "clumsies"
        messages = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
                "capabilities": {}, "clientInfo": {"name": "acceptance", "version": "1"}}},
            {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/list"},
            {"id": 3, "method": "tools/call", "params": {"name": "memory_recall",
                "arguments": {"session": "other", "query": QUERY, "request_id": "mcp-1"}}},
        ]
        # Wait for responses in sequence. A stdio transport may cancel in-flight
        # work when the client closes its input stream.
        proc = subprocess.Popen([self.cli, *srv["args"]], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, env=self.env, cwd=self.path,
                                text=True, encoding="utf-8")
        import threading
        deadline = threading.Timer(30, proc.kill)
        deadline.start()
        try:
            results = {}
            for msg in messages:
                proc.stdin.write(json.dumps({"jsonrpc": "2.0", **msg}) + "\n")
                proc.stdin.flush()
                if "id" not in msg:
                    continue
                while True:
                    line = proc.stdout.readline()
                    if not line:
                        raise AssertionError("MCP server closed before replying")
                    reply = json.loads(line)
                    if "id" in reply:
                        assert reply["id"] == msg["id"]
                        results[msg["id"]] = reply["result"]
                        break
            assert results[1]["serverInfo"]["name"] == "clumsies"
            assert {tool["name"] for tool in results[2]["tools"]} == {
                "memory_recall", "memory_observe", "memory_adopt", "memory_learn"}
            response = results[3]
            if authorized:
                assert not response.get("isError") and EXPECTED in str(response)
            else:
                assert response["isError"] and EXPECTED not in str(response)
            proc.stdin.close()
            assert proc.wait(timeout=8) == 0
        finally:
            deadline.cancel()
            if proc.poll() is None:
                proc.kill()
                proc.wait()
            proc.stdin.close()
            proc.stdout.close()

    def stop(self):
        self.env["CLUMSIES_NO_AUTOSTART"] = "1"
        try:
            self.run("stop")
        finally:
            self.env.pop("CLUMSIES_NO_AUTOSTART")
        wait_for("Daemon failed to stop", lambda: subprocess.run(
            [self.cli, "status"], env={**self.env, "CLUMSIES_NO_AUTOSTART": "1"},
            cwd=self.path, capture_output=True, timeout=5).returncode != 0)


def email_login(device, inbox, address):
    with subprocess.Popen([device.cli, "--json", "login", "--email", address, "--code-stdin"],
                          env=device.env, cwd=device.path, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
        try:
            recipient, code = inbox.get(timeout=15)
            assert recipient == address.lower()
            result, error = process.communicate(code + "\n", timeout=30)
            assert process.returncode == 0 and code not in error, error
            return json.loads(result)
        finally:
            if process.poll() is None:
                process.kill()


def check_browser_login(binary, root, origin, issuer, provider):
    class OnlyLoopback(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, req, fp, code, msg, headers, newurl):
            dest = urllib.parse.urlsplit(newurl)
            if dest.netloc not in allowed and not (
                    dest.scheme == "http" and dest.hostname == "127.0.0.1"
                    and dest.path.startswith("/clumsies/")):
                raise AssertionError("Unexpected identity redirect")
            return super().redirect_request(req, fp, code, msg, headers, newurl)

    allowed = {urllib.parse.urlsplit(url).netloc for url in (origin, issuer)}
    browser = urllib.request.build_opener(OnlyLoopback, urllib.request.ProxyHandler({}))
    device = Device(binary, root / ("browser-" + provider), origin)
    try:
        expected = None
        for _ in range(2):
            with (root / "challenge").open("w", encoding="utf-8") as log:
                process = subprocess.Popen(
                    [device.cli, "login", "--provider", provider], cwd=device.path, env=device.env,
                    stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=log,
                    text=True, encoding="utf-8")
                try:
                    def started():
                        if process.poll() is not None:
                            raise AssertionError("Browser login did not start")
                        return issuer + "/" in (root / "challenge").read_text(encoding="utf-8")

                    wait_for("No login challenge", started, seconds=12)
                    url = (root / "challenge").read_text(encoding="utf-8").splitlines()[1]
                    assert url.startswith(issuer + "/") and "code_challenge=" in url
                    with browser.open(url, timeout=10) as response:
                        assert response.status == 200
                        assert urllib.parse.urlsplit(response.geturl()).path.startswith("/clumsies/")
                    result, _ = process.communicate(timeout=12)
                    assert process.returncode == 0
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.wait()
            library = json.loads(result)["library"]
            assert expected in (None, library)
            expected = library
            assert device.run("status")["library"]["account"]["library"] == library
            assert device.run("logout")["remote_revoked"]
    finally:
        device.stop()
    print("PASS ", provider, "PKCE, loopback callback, redemption and second sign-in")
    return expected


def check_window(binary, root):
    """Only the packaged WebView can start this daemon. The probe cannot spawn it."""
    device = Device(binary, root / "window", f"http://127.0.0.1:{port()}")
    window = binary / ("clumsies-desktop.exe" if os.name == "nt" else "clumsies-desktop")
    env = {**device.env, "CLUMSIES_NO_AUTOSTART": "1"}
    with subprocess.Popen([window], env=device.env, cwd=device.path) as desktop:
        def ready():
            if desktop.poll() is not None:
                raise RuntimeError(f"Desktop exited before first request: {desktop.returncode}")
            response = subprocess.run([device.cli, "--json", "status"], env=env, cwd=device.path,
                                      capture_output=True, timeout=10)
            if response.returncode:
                return False
            status = json.loads(response.stdout)
            assert status["library"] is None and status["server"] == env["CLUMSIES_SERVER_URL"]
            return True

        try:
            wait_for("The installed WebView did not connect to the bundled daemon", ready, seconds=45)
        finally:
            if desktop.poll() is None:
                desktop.terminate()
                try:
                    desktop.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    desktop.kill()
                    desktop.wait(timeout=5)
            subprocess.run([device.cli, "stop"], env=env, cwd=device.path,
                           timeout=15, capture_output=True)
    print("PASS  Packaged desktop opened and started its sibling daemon in an empty profile")


def check_offline(binary, root):
    device = Device(binary, root / "offline", f"http://127.0.0.1:{port()}")
    assert device.run("status")["library"] is None
    try:
        for _ in range(3):
            device.run("stop")
            assert device.run("status")["library"] is None
        device.run("list", error="signed_out")
        device.mcp(False)
        assert device.run("hook", "--host", "codex", data={
            "hook_event_name": "UserPromptSubmit", "session_id": "isolated",
            "prompt": "No current account", "turn_id": "first"}) is None
        assert not (device.path / "codex").exists()
    finally:
        device.stop()
    print("PASS  Immediate restart, signed-out isolation, stdio MCP and graceful stop")


def check_hosts(device, library):
    settings = device.path / "codex" / "hooks.json"
    settings.parent.mkdir()
    other = {"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "other"}]}]}}
    settings.write_text(json.dumps(other))
    device.event("recall", "locked", "first", QUERY, error="denied")
    device.run("connect", "codex")
    device.run("connect", "codex")
    assert str(library) in settings.read_text()
    assert other["hooks"]["SessionStart"][0] in json.loads(settings.read_text())["hooks"]["SessionStart"]

    first = device.event("prompt", "intro", "prompt:1", CREATE)
    observation = first["observation"]
    assert len(observation["affected"]) == 1
    memory = observation["affected"][0]
    replay = device.event("prompt", "intro", "prompt:1", CREATE)
    assert replay["observation"]["duplicate"] and replay["observation"]["event"] == observation["event"]
    context = device.run("hook", "--host", "codex", "--managed", library, data={
        "hook_event_name": "UserPromptSubmit", "session_id": "second",
        "prompt": QUERY, "turn_id": "q"})
    assert EXPECTED in context["hookSpecificOutput"]["additionalContext"]
    check_direct_context(device, library, memory)
    device.mcp(True)

    path = device.path / "session.jsonl"
    lines = [
        {"type": "session_meta", "payload": {"id": "intro"}},
        {"type": "turn_context", "payload": {"turn_id": "1"}},
        {"type": "event_msg", "payload": {"type": "user_message", "message": CREATE}},
        {"type": "response_item", "payload": {"type": "reasoning", "text": "hidden-secret"}},
        {"type": "response_item", "payload": {"type": "function_call", "call_id": "tool",
         "name": "exec", "arguments": "privateargument"}},
        {"type": "response_item", "payload": {"type": "function_call_output", "call_id": "tool",
         "output": "privatestdout", "exit_code": 3}},
        {"type": "event_msg", "payload": {"type": "agent_message", "message": "收到。"}},
        {"sessionId": "claude-history", "type": "user", "uuid": "abc",
         "message": {"role": "user", "content": "请解释游标的作用。"}},
    ]
    path.write_text("\n".join(map(json.dumps, lines)), encoding="utf-8")
    report = device.run("import", path)
    assert report["imported"] == 4 and report["duplicates"] == 1, report
    assert device.run("import", path)["duplicates"] == 5
    detail = device.run("detail", observation["experience"])
    assert detail["episode"]["outcome"] == "进程退出码 3", detail["episode"]["outcome"]
    retained = [device.run("source", event["id"])["text"]
                for event in detail["observations"]["items"]]
    assert "exec" in retained and "进程退出码 3" in retained
    for forbidden in ("hidden-secret", "privateargument", "privatestdout"):
        assert forbidden not in str((detail, retained))
        assert not device.run("list", "search", "--search", forbidden)["items"]
    assert device.run("source", observation["event"])["text"] == CREATE
    assert device.run("list", "portrait")["items"][0]["id"] == memory
    print("PASS  Explicit permission, host hook, MCP, replay, JSONL overlap and traceability")
    return memory, observation


def check_direct_context(device, library, memory):
    """Connect grants direct prompt context without installing tools or skills."""
    device.run("connect", "claude")
    session = "context-window"

    def run(host, event, **payload):
        return device.run("hook", "--host", host, "--managed", library, data={
            "hook_event_name": event, "session_id": session, **payload})

    def submit(host, key):
        identity = "turn_id" if host == "codex" else "prompt_id"
        result = run(host, "UserPromptSubmit", prompt=QUERY, **{identity: key})
        assert result is not None, (host, key, "missing direct context")
        output = result["hookSpecificOutput"]
        assert output["hookEventName"] == "UserPromptSubmit"
        data = json.loads(output["additionalContext"].splitlines()[-1])
        return next(item for item in data["items"] if item["reference"]["id"] == memory)

    for host, path in [("codex", "codex/hooks.json"), ("claude", "claude/settings.json")]:
        config = json.loads((device.path / path).read_text())
        assert "mcpServers" not in config
        for event in ("SessionStart", "UserPromptSubmit"):
            managed = [h for g in config["hooks"][event] for h in g["hooks"]
                       if "--managed" in h.get("command", "")]
            assert len(managed) == 1
            assert managed[0]["type"] == "command" and not managed[0].get("async")
            assert f" hook --host {host} --managed {library}" in managed[0]["command"]
        initial = submit(host, "one")
        assert EXPECTED in initial["text"] and not initial["only_here"]
        assert any("比较" in terms for terms in initial["conditions"])
        assert "不要表" in initial["exceptions"]
        assert submit(host, "two") == {"reference": initial["reference"], "reuse": True}
        assert run(host, "SessionStart", source="compact") is None
        assert submit(host, "three") == initial
        assert submit(host, "three") == initial  # A retry needs a self-contained response.
    exception = run("codex", "UserPromptSubmit", prompt=QUERY + "，请不要表格", turn_id="except")
    if exception is not None:
        items = json.loads(exception["hookSpecificOutput"]["additionalContext"].splitlines()[-1])["items"]
        assert all(item["reference"]["id"] != memory for item in items)
    assert not (device.path / "codex" / "skills").exists()
    assert not (device.path / "codex" / "config.toml").exists()
    assert device.run("hook", "--host", "codex", "--managed", "00000000-0000-0000-0000-000000000001",
                      data={"session_id": session, "hook_event_name": "UserPromptSubmit",
                            "turn_id": "wrong-library", "prompt": QUERY}) is None
    device.run("configure", data={"observe": False})
    assert EXPECTED in submit("codex", "readonly")["text"]
    assert EXPECTED in submit("codex", "readonly-again")["text"]
    device.run("configure", data={"observe": True, "recall": False})
    assert run("codex", "UserPromptSubmit", prompt=QUERY, turn_id="paused") is None
    device.run("configure", data={"recall": True})
    assert EXPECTED in submit("codex", "resumed")["text"]
    device.run("disconnect", "claude")
    assert run("claude", "UserPromptSubmit", prompt=QUERY, prompt_id="disconnected") is None
    print("PASS  Direct Codex and Claude context, version reuse, compact reset and permission checks")


def check_replay(device, library):
    """Exercise current host event shapes without reading an installed profile."""
    device.run("connect", "claude")
    path = device.path / "replayed.jsonl"
    lines = []
    prompt = "请解释这一段记录"
    reply = "这是可见回答"
    for host, identity in [("codex", "turn_id"), ("claude", "prompt_id")]:
        for event in ["UserPromptSubmit", "Stop"]:
            payload = {
                "hook_event_name": event, "session_id": host, identity: "t",
                "prompt" if event == "UserPromptSubmit" else "last_assistant_message":
                    prompt if event == "UserPromptSubmit" else reply,
            }
            device.run("hook", "--host", host, "--managed", library, data=payload)
    lines.extend([
        {"type": "session_meta", "payload": {"id": "codex"}},
        {"type": "event_msg", "payload": {"type": "task_started", "turn_id": "t"}},
        {"type": "response_item", "payload": {"type": "message", "role": "user",
         "content": [{"type": "input_text", "text": "injectedmetadata"}]}},
        {"type": "event_msg", "payload": {"type": "item_completed", "turn_id": "t",
         "item": {"type": "UserMessage", "content": [{"type": "text", "text": prompt}]}}},
        {"type": "event_msg", "payload": {"type": "item_completed", "turn_id": "t",
         "item": {"type": "AgentMessage", "phase": "final_answer",
                  "content": [{"type": "Text", "text": reply}]}}},
        {"sessionId": "claude", "type": "user", "uuid": "u", "promptId": "t",
         "message": {"content": prompt}},
        {"sessionId": "claude", "type": "assistant", "uuid": "a",
         "message": {"content": [{"type": "text", "text": reply}], "stop_reason": "end_turn"}},
        {"sessionId": "supplement", "type": "user", "uuid": "one",
         "message": {"content": "检查导入边界"}},
        {"source": {"host": "invalid", "session": "s", "event": ""}, "actor": "user",
         "text": "invalidinputrecord"},
        {"sessionId": "supplement", "type": "assistant", "uuid": "two",
         "message": {"content": "两侧的有效消息应保留"}},
    ])
    path.write_text("\n".join(map(json.dumps, lines)), encoding="utf-8")
    report = device.run("import", path)
    assert report["duplicates"] == 4 and report["imported"] == 2, report
    assert report["invalid"] == 1 and report["first_invalid_line"] == 9, report
    assert device.run("import", path)["duplicates"] == 6
    for excluded in ["invalidinputrecord", "injectedmetadata"]:
        assert not device.run("list", "search", "--search", excluded)["items"]
    device.run("disconnect", "claude")
    print("PASS  Live hook overlap, current Codex and Claude formats, invalid line isolation")


def check_permissions(device):
    before = device.run("list", "experiences")["items"]
    device.run("configure", data={"observe": False})
    prompt = device.event("prompt", "pause", "private", QUERY + " privateprompt")
    assert prompt["observation"] is None and prompt["recall"]["record"]["offered"]
    device.event("observe", "pause", "reply", "privateanswer", "--actor", "assistant",
                 error="denied")
    device.run("import", device.path / "replayed.jsonl", error="denied")
    assert device.run("list", "experiences")["items"] == before
    device.run("configure", data={"observe": True, "recall": False})
    result = device.event("prompt", "observe-only", "start", QUERY)
    assert result["observation"] and result["recall"] is None
    device.event("recall", "observe-only", "ask", QUERY, error="denied")
    device.run("configure", data={"recall": True})
    print("PASS  Read-only recall, paused import, observation without recall")


def check_feedback(device):
    session = "comparison"
    result = device.event("prompt", session, "p1", QUERY)
    record = result["recall"]["record"]
    assert record["allowance"] == {"allowance_ms": 40, "budget_ms": 300}
    assert record["offered"]
    device.run("adopt", "--host", "codex", "--session", session, "--recall",
               record["id"], data=record["offered"][:1])
    for step, allowance in [(2, 120), (3, 300)]:
        reply = device.event("observe", session, f"reply:{step}", "只需要考虑速度。",
                             "--actor", "assistant")
        params = ("prompt", session, f"p{step}", "你还是没抓住重点", "--response-to", reply["event"])
        feedback = device.event(*params)
        new_record = feedback["recall"]["record"]
        assert new_record["allowance"]["allowance_ms"] == allowance, new_record
        assert new_record["response"] == "expand"
        assert device.event(*params)["recall"]["record"]["id"] == new_record["id"]
    assert device.event("prompt", "fresh", "1", "当时为什么这么做？")[
        "recall"]["record"]["allowance"]["allowance_ms"] == 40
    print("PASS  Adoption and negative feedback increase the allowance once per answer (40/120/300)")


def check_cloud(first, second, mail, key, observation):
    first.sync()
    inbox, container = mail
    # Move the disposable fixture beyond its 60-second resend cooldown.
    command("docker", "exec", container, "psql", "-U", "postgres", "-c",
            "UPDATE personal.email_sends SET sent_at=now()-interval '2 minutes'")
    email_login(second, inbox, "TESTER@example.org")
    second.sync()
    assert second.document(key)["fact"]["data"]["current"]["meaning"]["title"] == EXPECTED
    original = observation["event"]
    assert second.run("source", original)["availability"] == "not_on_device"
    assert not second.run("status")["library"]["settings"]["values"]["hosts"]
    first.run("configure", data={"sync_originals": True})
    second.run("configure", data={"sync_originals": True})
    first.sync()
    second.sync()
    assert second.run("source", original)["text"] == CREATE
    print("PASS  Two-device sync, device permissions and opt-in originals")

    before = second.document(key)
    meaning = before["fact"]["data"]["current"]["meaning"]
    new_title = "比较方案先列出维护费用"
    meaning.update(title=new_title, statement=new_title, guidance=new_title)
    second.run("correct", key, before["version"], data=meaning)
    second.run("revoke", key, before["version"], error="stale")
    second.sync()
    first.sync()
    assert first.document(key)["fact"]["data"]["current"]["meaning"]["title"] == new_title
    first.alter("revoke", key)
    assert not first.run("list", "portrait")["items"]
    first.alter("resume", key)
    assert first.run("list", "portrait")["items"]
    first.stop()
    assert first.document(key)["fact"]["data"]["current"]["meaning"]["title"] == new_title
    print("PASS  Version checks, correction, revocation, reinstatement and durable restart")

    experience = observation["experience"]
    first.alter("protect", experience)
    first.alter("release", experience, error="transition")
    first.alter("protect", experience, "--off")
    assert first.alter("release", experience) > 0
    first.sync()
    second.sync()
    page = second.run("source", original)
    assert page["availability"] == "discarded" and page["text"] is None
    assert second.run("detail", experience)["episode"]
    first.alter("delete", experience)
    first.sync()
    second.sync()
    second.run("detail", experience, error="missing")
    first.sync()
    first.run("disconnect", "codex")
    first.mcp(False)
    assert "other" in (first.path / "codex" / "hooks.json").read_text()
    assert "--managed" not in (first.path / "codex" / "hooks.json").read_text()
    first.run("logout")
    email_login(first, inbox, "separate@example.org")
    assert not first.run("list", "experiences")["items"]
    assert not first.run("list")["items"]
    print("PASS  Protected originals, irreversible release, deletion, disconnect and account isolation")


def check_repetition(device):
    device.run("configure", data={"hosts": ["codex"]})
    rule = "以后写周报的时候先概括完成的结果"
    first = device.event("observe", "meeting-1", "user", rule, "--actor", "user")
    replay = device.event("observe", "meeting-1", "user", rule, "--actor", "user")
    assert replay["duplicate"] and replay["event"] == first["event"]
    item = device.run("list", "portrait")["items"][0]
    assert item["scope"] == "写周报" and item["support"] == 1
    before = device.document(item["id"])["fact"]["data"]["retention"]
    second = device.event("observe", "meeting-2", "user", rule, "--actor", "user")
    assert first["experience"] != second["experience"]
    assert device.run("list", "portrait")["items"][0]["support"] == 2
    after = device.document(item["id"])["fact"]["data"]["retention"]
    assert after["half_life_days"] > before["half_life_days"]
    supplied = device.event("recall", "weekly", "lookup", "请写周报")
    assert any(hit["reference"]["id"] == item["id"] for hit in supplied["hits"]), supplied
    unrelated = device.event("recall", "unrelated", "lookup", "帮我选择桌面框架")
    assert all(hit["reference"]["id"] != item["id"] for hit in unrelated["hits"])
    report = device.alter("assess", item["id"])
    assert not report["released"] and device.document(item["id"])
    print("PASS  Independent experiences reinforce one scoped rule. Replay and inspection do not")


def check_analysis_grant(device):
    # No conversation is sent. A fresh grant is required even when the
    # origin stays the same and only the recipient's API route changes.
    device.run("configure", data={"external_analysis": True}, error="invalid")
    device.run("stop")
    origin = f"http://127.0.0.1:{port()}"
    key = secrets.token_hex(16)
    device.env.update(CLUMSIES_SYSTEMONE_URL=origin + "/first", CLUMSIES_SYSTEMONE_API_KEY=key)
    initial = device.run("status")
    assert initial["system_one"] == origin
    assert key not in str(initial) and "/first" not in str(initial)
    assert not initial["library"]["settings"]["values"]["external_analysis"]
    device.run("configure", data={"external_analysis": True})
    device.run("stop")
    device.env["CLUMSIES_SYSTEMONE_API_KEY"] = secrets.token_hex(16)
    unchanged = device.run("status")["library"]["settings"]
    assert unchanged["values"]["external_analysis"]
    device.run("stop")
    device.env["CLUMSIES_SYSTEMONE_URL"] = origin + "/second"
    changed = device.run("status")["library"]["settings"]
    assert not changed["values"]["external_analysis"] and changed["version"] != unchanged["version"]
    assert device.run("list", "portrait")["items"][0]["support"] == 2
    print("PASS  Restart keeps approval only for the same analysis service and route")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="Check signed-out desktop integration only")
    parser.add_argument("--skip-build", action="store_true", help="Use existing local binaries")
    parser.add_argument("--release", action="store_true", help="Check the optimized build")
    parser.add_argument("--bin-dir", type=Path, help="Test already packaged CLI and daemon")
    parser.add_argument("--window", action="store_true", help="Open the bundled desktop in a disposable profile")
    parser.add_argument("--oidc", action="store_true", help="Also start the disposable OpenID Connect provider")
    args = parser.parse_args()
    if args.window and not args.bin_dir:
        parser.error("--window requires --bin-dir with the packaged executables")
    if args.offline and args.oidc:
        parser.error("--oidc requires the cloud tests")
    if not args.skip_build and not args.bin_dir:
        packages = ["-p", "clumsies", "-p", "clumsiesd"]
        if not args.offline:
            packages.extend(["-p", "server"])
        subprocess.run(["cargo", "build", "--locked", "--bins", *packages,
                        *(["--release"] if args.release else [])], check=True, cwd=ROOT)
    if args.bin_dir:
        binary = args.bin_dir.resolve()
    else:
        metadata = json.loads(command("cargo", "metadata", "--format-version", "1", "--no-deps"))
        binary = Path(metadata["target_directory"]) / ("release" if args.release else "debug")
    with tempfile.TemporaryDirectory(prefix="clumsies-check-") as directory:
        root = Path(directory).resolve()
        if args.window:
            check_window(binary, root)
        check_offline(binary, root)
        if args.offline:
            return
        provider = identity_provider() if args.oidc else nullcontext(None)
        with provider as issuer, providers() as (number, inbox), cloud(binary, root, number, issuer) as (url, container):
            github = check_browser_login(binary, root, url, f"http://127.0.0.1:{number}", "github")
            if issuer:
                google = check_browser_login(binary, root, url, issuer, "google")
                assert github != google
            first = Device(binary, root / "device-a", url)
            second = Device(binary, root / "device-b", url)
            # These are two independent libraries on the executing OS.
            try:
                account = email_login(first, inbox, "tester@example.org")
                assert account["library"] != github
                assert not first.run("list")["items"]
                memory, event = check_hosts(first, account["library"])
                check_replay(first, account["library"])
                check_permissions(first)
                check_feedback(first)
                check_cloud(first, second, (inbox, container), memory, event)
                check_repetition(first)
                check_analysis_grant(first)
            finally:
                for device in (first, second):
                    device.env["CLUMSIES_NO_AUTOSTART"] = "1"
                    subprocess.run([device.cli, "stop"], cwd=device.path,
                                   env=device.env, timeout=10, capture_output=True)


if __name__ == "__main__":
    main()
