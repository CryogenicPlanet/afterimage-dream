"""Offline checks for the tool boundary. No provider processes."""

import unittest
from unittest.mock import patch
import bridge


class Boundary(unittest.TestCase):
    def ask(self, role, name, args, *, can_confide=False, can_photograph=False, accepted=False):
        response = {"ok": True, "result": "walk started"}
        with (
            patch.object(bridge, "emit") as emit,
            patch.object(bridge, "receive", return_value=response) as receive,
            patch.object(bridge, "role", role, create=True),
            patch.object(bridge, "spec", bridge.tool(role, can_confide, can_photograph), create=True),
        ):
            result = bridge.perform(name, args)
            if accepted:
                receive.assert_called_once()
                emit.assert_called_once()
                self.assertEqual(result, response)
                return emit.call_args.kwargs
            emit.assert_not_called()
            receive.assert_not_called()
            self.assertFalse(result["ok"])

    def test_role_scoping_and_disclosure(self):
        call = dict(
            action="confide", target="player", activity="Opens her album", suspicion=0
        )
        self.ask("guest", "act", call)
        self.ask("guest", "act", call, can_confide=True, accepted=True)
        self.ask("guest", "act", dict(call, target="Nico"), can_confide=True)
        picture = dict(call, action="photograph", target="camera")
        self.ask("guest", "act", picture, can_confide=True)
        self.ask("guest", "act", picture)
        self.ask("guest", "act", picture, can_photograph=True, accepted=True)
        self.ask("guest", "act", dict(picture, target="Ada"), can_photograph=True)
        self.ask("passenger", "act", dict(action="confide", suspicion=0))
        self.ask("architect", "act", call)
        self.ask("guest", "rewrite_world", dict(code="w.gravity=0.2", weight=0))

    def test_invalid_actions_are_never_forwarded(self):
        ok = dict(
            action="visit", target="camera", activity="Heads to the tripod", suspicion=0
        )
        for k, v in [
            ("suspicion", False),
            ("suspicion", -1),
            ("suspicion", 5),
            ("suspicion", 0.5),
            ("target", 2),
            ("target", ""),
            ("target", "x" * 65),
            ("activity", "\n"),
            ("action", "invent"),
            ("untrusted", None),
        ]:
            self.ask("guest", "act", dict(ok, **{k: v}))
        self.assertEqual(self.ask("guest", "act", ok, accepted=True), ok)
        for src in [None, [], {}, 0, " ", "x\0y"]:
            self.ask("architect", "rewrite_world", dict(code=src, weight=0))

    def test_confirmation_uses_simulation_ack(self):
        ok = dict(code="w.gravity=0.2;", weight=3)
        self.assertEqual(
            self.ask("architect", "rewrite_world", ok, accepted=True),
            dict(action="rewrite", **ok),
        )
        self.ask("passenger", "act", dict(action="sit", suspicion=1), accepted=True)


if __name__ == "__main__":
    unittest.main()
