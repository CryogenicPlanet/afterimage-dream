"""Drive the original bridge against a private, offline app-server double."""
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile


def app_server():
    def send(**event):
        print(json.dumps(event), flush=True)

    def receive():
        return json.loads(input())

    msg = receive()
    assert msg["method"] == "initialize"
    send(id=msg["id"], result={})
    assert receive()["method"] == "initialized"
    msg = receive()
    assert msg["method"] == "thread/start"
    params = msg["params"]
    assert params["ephemeral"] and params["isolatedDynamicTools"]
    tool = params["dynamicTools"][0]["name"]
    assert tool in ("act", "rewrite_world")
    send(id=msg["id"], result={"thread": {"id": "fixture"}})
    while True:
        msg = receive()
        assert msg["method"] == "turn/start"
        text = msg["params"]["input"][0]["text"]
        if tool == "rewrite_world":
            args = dict(code="w.snow=0.67;stage('toast')", weight=0)
            answer = "A toast and a little snow."
        else:
            assert "visitor (player) says" in text or "Private decision" in text
            args = dict(action="follow", target="player", activity="Following", suspicion=2)
            answer = "I'll follow you."
        send(id=75, method="item/tool/call", params=dict(tool=tool, arguments=args))
        receipt = receive()
        assert receipt["id"] == 75
        ok = receipt["result"]["success"]
        if "Private decision" in text:
            assert not ok  # stale automatic decision must be rejected
            answer = ""
        else:
            assert ok
        for word in answer.split(" "):
            send(method="item/agentMessage/delta", params=dict(threadId="fixture", delta=word + " "))
        send(method="turn/completed", params=dict(threadId="fixture", turn=dict(status="completed")))


if __name__ == "__main__":
    if Path(sys.argv[0]).name == "codex":
        app_server()
    else:
        root = Path(sys.argv[1]).resolve()
        original = Path(sys.argv[2]).resolve()
        root.mkdir(parents=True, exist_ok=True)
        cli = root / "codex"
        cli.write_text("#!" + sys.executable + "\n" + Path(__file__).read_text())
        cli.chmod(0o700)
        # Do not search the system PATH for an actual model provider.
        os.environ["PATH"] = str(root)
        os.environ["HOME"] = str(root)
        original_temp = tempfile.TemporaryDirectory
        tempfile.TemporaryDirectory = lambda **opts: original_temp(dir=root, prefix=opts["prefix"])
        sys.argv = [str(original)]
        runpy.run_path(str(original), run_name="__main__")
