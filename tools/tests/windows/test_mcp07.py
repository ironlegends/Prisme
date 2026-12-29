"""Exercise the stdio bridge against only the isolated studio-lab server."""

import json
import os
import queue
import subprocess
import sys
import threading
import time
from contextlib import contextmanager
from pathlib import Path

from studio_windows import click, isolated


@contextmanager
def bridge(exe, data):
    env = dict(os.environ, LOCALAPPDATA=str(data.parent), PRISME_WIN32_TEST="1")
    process = subprocess.Popen(
        [str(exe.resolve()), "--mcp"],
        env=env,
        creationflags=subprocess.CREATE_NO_WINDOW,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    lines = queue.SimpleQueue()

    def pipe():
        for line in process.stdout:
            lines.put(line)
        lines.put(None)

    reader = threading.Thread(target=pipe)
    reader.start()

    def send(message):
        payload = (
            message if isinstance(message, bytes) else json.dumps(message).encode()
        )
        process.stdin.write(payload + b"\n")
        process.stdin.flush()

    def receive():
        line = lines.get(timeout=6)
        assert line and line.endswith(b"\n") and len(line) <= 65536
        reply = json.loads(line.decode("utf-8"))
        assert reply["jsonrpc"] == "2.0" and ("error" in reply) != ("result" in reply)
        assert b"private-test" not in line and b"LOCALAPPDATA" not in line
        return reply

    try:
        yield send, receive
    finally:
        try:
            process.stdin.close()
            process.wait(timeout=5)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=5)
            reader.join(timeout=3)
            process.stdout.close()
            error = process.stderr.read()
            process.stderr.close()
            assert not reader.is_alive() and process.returncode == 0 and not error, (
                error
            )
            assert lines.get(timeout=1) is None


def check(exe):
    with (
        isolated(exe, language="en") as (h, data),
        bridge(exe, data) as (send, receive),
    ):
        number = 0

        def rpc(method, **params):
            nonlocal number
            number += 1
            send({"jsonrpc": "2.0", "id": number, "method": method, "params": params})
            reply = receive()
            assert reply["id"] == number
            return reply

        def tool(name, *, success=True, **arguments):
            reply = rpc("tools/call", name="prisme_" + name, arguments=arguments)
            result = reply["result"]
            assert result["isError"] != success, result
            if success:
                value = result["structuredContent"]
                assert json.loads(result["content"][0]["text"]) == value
                return value

        version = "2025-11-25"
        info = rpc(
            "initialize",
            protocolVersion=version,
            capabilities={},
            clientInfo={"name": "private-test", "version": "1"},
        )["result"]
        assert info["protocolVersion"] == version
        assert info["capabilities"] == {"tools": {}}
        assert "error" in rpc("tools/list")
        send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        assert len(rpc("tools/list")["result"]["tools"]) == 6
        tool("status", success=False)
        tool("effects", success=False)
        click(h, 176)
        click(h, 580)
        initial = tool("status")
        assert set(initial) == {"scene", "brightness", "paused"}
        page = tool("effects", offset=0, limit=3)
        assert page["next"] == 3
        assert page["effects"][0] == {"index": 1, "name": "Northern lights"}
        for index in [0, 12, 13, 14, 15, 16]:
            tool("scene", index=index, success=False)
        tool("color", hex="ffffaa", brightness=101, success=False)
        assert "error" in rpc("tools/call", name="prisme_resume", arguments={})
        send(
            {
                "jsonrpc": "2.0",
                "method": "tools/call",
                "params": {"name": "prisme_pause"},
            }
        )
        for invalid in [b"\xff", b"x" * 66000, b'{"id":22,"id":23}']:
            send(invalid)
            assert receive()["error"]["code"] == -32700
        assert tool("status") == initial
        assert tool("scene", index=1, brightness=37) == {
            "scene": 1,
            "brightness": 37,
            "paused": False,
        }
        time.sleep(0.3)
        assert tool("color", hex="ed9811", brightness=42) == {
            "scene": 4,
            "brightness": 42,
            "paused": False,
        }
        time.sleep(0.3)
        assert tool("brightness", brightness=17)["brightness"] == 17
        time.sleep(0.3)
        assert tool("pause")["paused"]
        time.sleep(0.45)
        tool("scene", index=1, success=False)
        click(h, 580)
        tool("status", success=False)
        assert rpc("ping")["result"] == {}
    print("OK · stdio negotiation, API consent, six tools, input bounds and revocation")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
