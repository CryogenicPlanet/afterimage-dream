"""One persistent provider session per actor per scene. Only game IO on stdio."""

import json
import os
import signal
import socket
import subprocess
import sys
import tempfile


GROUNDING = (
    "Stay in role. Use only your own actions. A walk or invitation just accepted by "
    "the game is still in progress. Never claim you arrived, gave an item, met "
    "someone, or finished a task until you observe that result. Speak in one "
    "short sentence, without stage directions. If you act, let the game show it."
)


def packet(obj):
    return (json.dumps(obj, ensure_ascii=False) + "\n").encode()


def emit(**obj):
    sys.stdout.buffer.write(packet(obj))
    sys.stdout.buffer.flush()


def receive():
    line = sys.stdin.buffer.readline()
    if not line:
        raise SystemExit()
    return json.loads(line)


def tool(role, allow_confession=False, allow_picture=False, allow_inspection=False):
    if role == "guest":
        actions = ["visit", "follow", "stay", "dance", "avoid", "invite"]
        description = (
            "Set your own immediate intention. Moving takes time. No narration. "
            "To accompany the speaker, use follow with target player, even if "
            "they gave a name or destination. Visit goes ahead alone."
        )
        if allow_inspection:
            actions.append("inspect")
            description += " Use inspect with an area name when asked to check evidence and return to the visitor."
        if allow_picture:
            actions.append("photograph")
            description += " Use photograph with target camera to take the picture when asked."
        if allow_confession:
            actions.append("confide")
            description += " Use confide with target player if you choose to share the memory you protect."
        return dict(
            name="act",
            description="Choose your own goal and move or act. No narration.",
            inputSchema=dict(
                type="object",
                properties=dict(
                    action=dict(type="string", enum=actions, description=description),
                    target=dict(
                        type="string",
                        description="player for the speaker, exact guest name, named area for visit, or here for stay",
                    ),
                    activity=dict(
                        type="string",
                        description="Short visible action, no private thoughts or spoilers",
                    ),
                    suspicion=dict(type="integer", minimum=0, maximum=4),
                ),
                required=["action", "target", "activity", "suspicion"],
                additionalProperties=False,
            ),
        )
    if role == "architect":
        return dict(
            name="rewrite_world",
            description="Install a live JavaScript rule in the simulation. Provide the function body only.",
            inputSchema=dict(
                type="object",
                properties=dict(
                    code=dict(type="string"),
                    weight=dict(
                        type="integer",
                        minimum=0,
                        maximum=4,
                        description="How anomalous the change looks to witnesses, from routine 0 to impossible 4",
                    ),
                ),
                required=["code", "weight"],
                additionalProperties=False,
            ),
        )
    else:
        name, desc = (
            "act",
            "Take a physical action. check opens your locker, giveKey hands your key to the stranger, board leaves on the train.",
        )
        options = [
            "check",
            "hide",
            "board",
            "wait",
            "watch",
            "giveKey",
            "observe",
            "sit",
            "taxi",
            "reconsider",
        ]
    return dict(
        name=name,
        description=desc,
        inputSchema=dict(
            type="object",
            properties={
                "action": dict(type="string", enum=options),
                "suspicion": dict(
                    type="integer",
                    minimum=0,
                    maximum=4,
                    description="How much this experience raises your personal suspicion. 0 ordinary, 4 impossible.",
                ),
            },
            required=["action", "suspicion"],
            additionalProperties=False,
        ),
    )


def role_tools(role, ability):
    enabled = ability.split(",")
    return tool(role, "confide" in enabled, "photograph" in enabled, "inspect" in enabled)


def mcp(role, path, ability=""):
    spec = role_tools(role, ability)
    for line in sys.stdin:
        msg = json.loads(line)
        if "id" not in msg:
            continue
        method = msg["method"]
        if method == "initialize":
            result = dict(
                protocolVersion=msg["params"]["protocolVersion"],
                capabilities={"tools": {}},
                serverInfo=dict(name="station", version="1"),
            )
        elif method == "tools/list":
            result = {"tools": [spec]}
        elif method == "tools/call":
            with socket.socket(socket.AF_UNIX) as conn:
                conn.connect(path)
                conn.sendall(packet(msg["params"]))
                ack = json.loads(conn.makefile().readline())
            result = dict(
                isError=not ack["ok"], content=[dict(type="text", text=ack["result"])]
            )
        elif method == "ping":
            result = {}
        else:
            emit(
                jsonrpc="2.0",
                id=msg["id"],
                error=dict(code=-32601, message="Unknown method"),
            )
            continue
        emit(jsonrpc="2.0", id=msg["id"], result=result)


def perform(name, args):
    if name != spec["name"] or not isinstance(args, dict):
        return dict(ok=False, result="Invalid action")
    if set(args) != set(spec["inputSchema"]["required"]):
        return dict(ok=False, result="Use exactly the documented action fields")
    weight = args.get("weight" if role == "architect" else "suspicion")
    if type(weight) is not int or not 0 <= weight <= 4:
        return dict(ok=False, result="Expected an integer severity from 0 to 4")
    if role == "architect":
        if (
            not isinstance(args.get("code"), str)
            or not args["code"].strip()
            or "\0" in args["code"]
        ):
            return dict(ok=False, result="Missing rule")
        if len(args["code"].encode("utf-8")) > 12 * 1024:
            return dict(ok=False, result="Rule exceeds 12 KiB. Use functions and loops.")
        emit(action="rewrite", code=args["code"], weight=args.get("weight"))
    else:
        if (
            args.get("action")
            not in spec["inputSchema"]["properties"]["action"]["enum"]
        ):
            return dict(ok=False, result="Invalid action")
        if role == "guest":
            if not all(
                isinstance(args.get(field), str)
                and 0 < len(args[field].strip()) <= limit
                and not any(ord(c) < 32 for c in args[field])
                for field, limit in (("activity", 144), ("target", 64))
            ):
                return dict(
                    ok=False, result="Use a place or person, and one short activity"
                )
            recipient = {"confide": "player", "photograph": "camera"}.get(args["action"])
            if recipient and args["target"].lower() != recipient:
                return dict(ok=False, result="Target must be " + recipient)
            emit(
                action=args["action"],
                target=args.get("target"),
                activity=args.get("activity"),
                suspicion=args.get("suspicion"),
            )
        else:
            emit(action=args["action"], suspicion=args.get("suspicion"))
    return receive()


def send(**obj):
    proc.stdin.write(packet(obj))
    proc.stdin.flush()


def codex():
    send(
        id=1,
        method="initialize",
        params=dict(
            clientInfo=dict(name="night_service", version="1"),
            capabilities=dict(experimentalApi=True),
        ),
    )
    thread = None
    for line in proc.stdout:
        event = json.loads(line)
        m = event.get("method")
        p = event.get("params", {})
        if "error" in event:
            raise RuntimeError("provider request failed")
        if m == "item/tool/call":
            a = perform(p["tool"], p["arguments"])
            send(
                id=event["id"],
                result=dict(
                    success=a["ok"],
                    contentItems=[dict(type="inputText", text=a["result"])],
                ),
            )
        elif m and "id" in event:
            send(id=event["id"], error=dict(code=-32601, message="No such capability"))
        elif event.get("id") == 1:
            send(method="initialized")
            send(
                id=2,
                method="thread/start",
                params=dict(
                    model=model,
                    serviceTier="priority",
                    ephemeral=True,
                    isolatedDynamicTools=True,
                    environments=[],
                    selectedCapabilityRoots=[],
                    baseInstructions=persona,
                    developerInstructions=GROUNDING
                    if role != "architect"
                    else "For a dream request, immediately call rewrite_world without preamble. On success end silently. The game reports the actual effect. On rejection use the diagnostic to correct the entire proposal. Up to 2 repairs. Stop after the first acceptance. Answer questions about the simulation concisely.",
                    dynamicTools=[dict(type="function", **spec)],
                ),
            )
        elif event.get("id") == 2:
            thread = event["result"]["thread"]["id"]
            emit(ready=True)
            turn = 3
            item = receive()
            send(
                id=turn,
                method="turn/start",
                params=dict(
                    threadId=thread,
                    input=[dict(type="text", text=item["text"])],
                    effort="low",
                ),
            )
        elif m == "item/agentMessage/delta" and p.get("threadId") == thread:
            emit(delta=p["delta"])
        elif m == "turn/completed" and p.get("threadId") == thread:
            if p["turn"]["status"] != "completed":
                raise RuntimeError("turn failed")
            emit(done=True)
            item = receive()
            turn += 1
            send(
                id=turn,
                method="turn/start",
                params=dict(
                    threadId=thread,
                    input=[dict(type="text", text=item["text"])],
                    effort="low",
                ),
            )


def claude(listener):
    import threading

    # Only the tool thread reads the game's acknowledgement while Claude is mid-turn.
    def tools():
        while True:
            conn, _ = listener.accept()
            with conn:
                msg = json.loads(conn.makefile().readline())
                conn.sendall(packet(perform(msg.get("name"), msg.get("arguments"))))

    threading.Thread(target=tools, daemon=True).start()
    emit(ready=True)
    while True:
        item = receive()
        send(type="user", message=dict(role="user", content=item["text"]))
        for line in proc.stdout:
            obj = json.loads(line)
            if obj.get("type") == "stream_event":
                delta = obj["event"].get("delta", {})
                if delta.get("type") == "text_delta":
                    emit(delta=delta["text"])
            if obj.get("type") == "result":
                if obj.get("is_error"):
                    raise RuntimeError("turn failed")
                emit(done=True)
                break
        else:
            return


if __name__ == "__main__":
    if len(sys.argv) > 1:
        mcp(*sys.argv[1:])
        sys.exit()

    def stop(*_):
        raise SystemExit()

    signal.signal(signal.SIGTERM, stop)
    init = receive()
    role, model, persona = init["role"], init["model"], init["persona"]
    ability = ""
    if role == "guest":
        if init.get("can_confide") is True:
            ability = "confide"
        if init.get("can_photograph") is True:
            ability = ",".join(filter(None, (ability, "photograph")))
        if init.get("can_inspect") is True:
            ability = ",".join(filter(None, (ability, "inspect")))
    spec = role_tools(role, ability)
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="station-") as cwd:
        is_codex = model.startswith("gpt-")
        if is_codex:
            cmd = [
                "codex",
                "app-server",
                "--stdio",
                "--disable",
                "apps",
                "--disable",
                "memories",
                "--disable",
                "shell_tool",
            ]
        else:
            path = cwd + "/game.sock"
            listener = socket.socket(socket.AF_UNIX)
            listener.bind(path)
            listener.listen()
            mcp_config = {
                "mcpServers": {
                    "station": {
                        "command": sys.executable,
                        "args": [os.path.abspath(__file__), role, path, ability],
                    }
                }
            }
            cmd = [
                "claude",
                "-p",
                "--model",
                model,
                "--restricted",
                "--tools",
                "",
                "--strict-mcp-config",
                "--setting-sources",
                "",
                "--mcp-config",
                json.dumps(mcp_config),
                "--allowedTools",
                "mcp__station__" + spec["name"],
                "--no-session-persistence",
                "--system-prompt",
                persona + ("\n" + GROUNDING if role != "architect" else ""),
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--include-partial-messages",
                "--verbose",
            ]
        proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            stdin=-1,
            stdout=-1,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        try:
            if is_codex:
                codex()
            else:
                claude(listener)
        finally:
            if proc.poll() is None:
                os.killpg(proc.pid, signal.SIGTERM)
                try:
                    proc.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    os.killpg(proc.pid, signal.SIGKILL)
                    proc.wait()
