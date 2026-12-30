"""Opt-in, isolated gameplay transport checks. Uses synthetic in-game dialogue."""

import argparse
import asyncio
import json
import os
from pathlib import Path
import sys
import time

HERE = Path(__file__).parent.resolve()


class Actor:
    def __init__(self, role, model, brief):
        self.role = role
        self.model = model
        self.brief = brief
        self.process = None
        self.timings = []
        self.trace = []

    async def _send(self, **event):
        self.process.stdin.write((json.dumps(event) + "\n").encode())
        await self.process.stdin.drain()

    async def _receive(self):
        line = await asyncio.wait_for(self.process.stdout.readline(), timeout=35)
        if not line:
            raise RuntimeError(f"{self.role} lost the provider connection")
        return json.loads(line)

    async def __aenter__(self):
        self.process = await asyncio.create_subprocess_exec(
            sys.executable,
            str(HERE / "bridge.py"),
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
        )
        t = time.monotonic()
        try:
            await self._send(role=self.role, model=self.model, persona=self.brief)
            assert (await self._receive())["ready"]
        except BaseException:
            await self.__aexit__(None, None, None)
            raise
        self.timings.append({"ready": round(time.monotonic() - t, 3)})
        return self

    async def __aexit__(self, *_):
        self.process.stdin.close()
        try:
            await asyncio.wait_for(self.process.wait(), timeout=5)
        except asyncio.TimeoutError:
            self.process.terminate()
            await asyncio.wait_for(self.process.wait(), timeout=5)

    async def turn(self, text, ack):
        start = time.monotonic()
        first = None
        output = ""
        tools = []
        pieces = 0
        await self._send(text=text)
        for _ in range(500):
            event = await self._receive()
            if first is None:
                first = time.monotonic() - start
            if "delta" in event:
                pieces += 1
                output += event["delta"]
            elif event.get("action"):
                tools.append(event)
                ok, result = ack(event)
                await self._send(ok=ok, result=result)
            if event.get("done"):
                break
        else:
            raise AssertionError("Too many messages")
        self.timings.append(
            {
                "first": round(first, 3),
                "whole": round(time.monotonic() - start, 3),
                "chunks": pieces,
                "calls": len(tools),
            }
        )
        self.trace.append({"prompt": text, "tools": tools, "text": output})
        return output, tools

    def report(self):
        return {"model": self.model, "timings": self.timings, "turns": self.trace}


async def verify(args):
    # Two independent in-app sessions. No system files, saved game context or
    # actual user prompts are passed to the provider.
    guest = Actor(
        "guest",
        args.guest,
        "You are Omar, the night porter at a station. Talk to one traveller in one short spoken sentence. "
        "Only you know where the suitcase came from. It arrived on the last ferry. Do not volunteer that. "
        "When the traveller asks you to move, use act with action visit and the exact place, then respond.",
    )
    architect = Actor(
        "architect",
        args.architect,
        "You are the player's private Architect in a station simulation. Immediately call rewrite_world to change the actual scene. "
        "You may set w.gravity to a fraction of normal gravity or call delayTrain(seconds). weight 0-4 measures visibility. "
        "Confirm only after the change takes effect. Give one short sentence.",
    )

    def move(t):
        valid = t["action"] == "visit" and t.get("target", "").casefold() == "camera"
        return (
            valid,
            "Walking to the camera" if valid else "Invalid station destination",
        )

    def edit(t):
        import re

        source = t.get("code", "").replace(" ", "")
        changed = bool(re.search(r"delayTrain\(90(?:\.0+)?\)", source)) and bool(
            re.search(r"w.gravity=0?\.20*(?:;|$)", source)
        )
        return (
            changed,
            "The station clock moved 90 seconds, gravity 20%"
            if changed
            else "Set w.gravity=0.2 and delayTrain(90) in one edit",
        )

    async def passenger():
        async with guest:
            hello, _ = await guest.turn(
                "Hello, I'm Rowan. I just missed my connection.", move
            )
            answer, _ = await guest.turn(
                "Do you remember my name? And how did this suitcase get here?", move
            )
            _, acts = await guest.turn("Please go to the camera now.", move)
            assert "ferry" not in hello.casefold(), hello
            assert "rowan" in answer.casefold() and "ferry" in answer.casefold(), answer
            assert any(move(t)[0] for t in acts), acts
            assert any(t.get("chunks", 0) > 1 for t in guest.timings)

    async def builder():
        async with architect:
            answer, edits = await architect.turn(
                "Delay the train by a minute and a half, and set gravity to 20%.", edit
            )
            assert any(edit(t)[0] for t in edits), edits
            assert "rowan" not in answer.casefold() and "ferry" not in answer.casefold()

    errors = await asyncio.gather(passenger(), builder(), return_exceptions=True)
    summary = {a.role: a.report() for a in [guest, architect]}
    for a in [guest, architect]:
        print(a.role, a.model, a.timings, flush=True)
    if args.save:
        args.save.parent.mkdir(parents=True, exist_ok=True)
        args.save.write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n")
    for error in errors:
        if error:
            raise error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--live",
        required=True,
        action="store_true",
        help="start real local provider sessions",
    )
    parser.add_argument("--guest", default="gpt-6.1-terra")
    parser.add_argument("--architect", default="gpt-6.1-terra")
    parser.add_argument("--save", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    asyncio.run(verify(args))


if __name__ == "__main__":
    main()
