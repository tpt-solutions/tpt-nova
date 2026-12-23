"""Unit tests for the TPT Nova MCP server. Run: python -m unittest discover -s tools/mcp"""

import io
import json
import os
import tempfile
import unittest

import nova_mcp as m


def call(project_dir, name, arguments=None):
    req = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
           "params": {"name": name, "arguments": arguments or {}}}
    return m.handle(req, project_dir)["result"]


class ValidationTests(unittest.TestCase):
    def test_accepts_each_op_shape(self):
        m.validate_commands([
            {"op": "spawn", "name": "p", "translation": [1, 0, 0], "mesh": "cube"},
            {"op": "despawn", "target": {"Name": "p"}},
            {"op": "set_transform", "target": {"Id": "e0#0"}, "scale": [2, 2, 2]},
            {"op": "set_rotation", "target": {"Id": "e0#0"}, "rotation_euler_xyz": [0, 0.5, 0]},
            {"op": "crop_splat", "target": {"Id": "e1#0"}, "min": [0, 0, 0], "max": [1, 1, 1]},
            {"op": "regenerate_splat_proxy", "target": {"Name": "cloud"}},
        ])

    def test_rejects_unknown_op_and_missing_fields(self):
        with self.assertRaisesRegex(m.ToolError, "unknown op"):
            m.validate_commands([{"op": "explode"}])
        with self.assertRaisesRegex(m.ToolError, "missing `rotation_euler_xyz`"):
            m.validate_commands([{"op": "set_rotation", "target": {"Id": "e0#0"}}])

    def test_rejects_bad_target_and_vector(self):
        with self.assertRaisesRegex(m.ToolError, "target must be"):
            m.validate_commands([{"op": "despawn", "target": {"id": "e0#0"}}])
        with self.assertRaisesRegex(m.ToolError, "only numbers"):
            m.validate_commands([{"op": "spawn", "translation": [1, "x", 0]}])
        with self.assertRaisesRegex(m.ToolError, "3 numbers"):
            m.validate_commands([{"op": "spawn", "translation": [1, 0]}])

    def test_rejects_too_many_commands(self):
        with self.assertRaisesRegex(m.ToolError, "at most"):
            m.validate_commands([{"op": "despawn", "target": {"Id": "e0#0"}}] * (m.MAX_COMMANDS + 1))


class ToolTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="nova_mcp_")

    def tearDown(self):
        for name in os.listdir(self.dir):
            os.remove(os.path.join(self.dir, name))
        os.rmdir(self.dir)

    def test_write_commands_writes_a_protocol_1_file(self):
        result = call(self.dir, "write_commands", {"commands": [
            {"op": "set_rotation", "target": {"Id": "e0#0"}, "rotation_euler_xyz": [0, 0.1, 0]}
        ]})
        self.assertFalse(result["isError"])
        with open(os.path.join(self.dir, m.CONTROL_FILE), encoding="utf-8") as f:
            written = json.load(f)
        self.assertEqual(written["protocol"], 1)
        self.assertEqual(written["commands"][0]["op"], "set_rotation")
        # No temp files are left behind.
        self.assertEqual(os.listdir(self.dir), [m.CONTROL_FILE])

    def test_write_commands_reports_a_bad_command_and_writes_nothing(self):
        result = call(self.dir, "write_commands", {"commands": [{"op": "nope"}]})
        self.assertTrue(result["isError"])
        self.assertFalse(os.path.exists(os.path.join(self.dir, m.CONTROL_FILE)))

    def test_read_telemetry_and_list_entities(self):
        telemetry = {"tick": 30, "entities": [
            {"id": "e0#0", "components": {"Transform": {}, "Mesh": {}}},
            {"id": "e1#0", "components": {"Light": {}}},
        ]}
        with open(os.path.join(self.dir, m.TELEMETRY_FILE), "w", encoding="utf-8") as f:
            json.dump(telemetry, f)
        listed = json.loads(call(self.dir, "list_entities")["content"][0]["text"])
        self.assertEqual(listed["tick"], 30)
        self.assertEqual(listed["entities"][0], {"id": "e0#0", "components": ["Mesh", "Transform"]})

    def test_missing_telemetry_is_a_message_not_an_error(self):
        result = call(self.dir, "read_telemetry")
        self.assertFalse(result["isError"])
        self.assertIn("no telemetry", result["content"][0]["text"])


class ProtocolTests(unittest.TestCase):
    def test_initialize_and_tools_list(self):
        init = m.handle({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}, ".")
        self.assertEqual(init["result"]["protocolVersion"], m.PROTOCOL_VERSION)
        listed = m.handle({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}, ".")
        names = {t["name"] for t in listed["result"]["tools"]}
        self.assertEqual(names, {"read_telemetry", "list_entities", "read_control", "write_commands"})

    def test_notifications_get_no_response(self):
        self.assertIsNone(m.handle({"jsonrpc": "2.0", "method": "notifications/initialized"}, "."))

    def test_unknown_method_and_tool_are_errors(self):
        self.assertEqual(m.handle({"jsonrpc": "2.0", "id": 3, "method": "nope"}, ".")["error"]["code"], -32601)
        self.assertEqual(
            m.handle({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "nope"}}, ".")["error"]["code"],
            -32602,
        )

    def test_serve_handles_a_session_and_survives_bad_json(self):
        requests = "\n".join([
            json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            "{not json",
            json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json.dumps({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
        ]) + "\n"
        out = io.StringIO()
        m.serve(io.StringIO(requests), out, ".")
        lines = [json.loads(line) for line in out.getvalue().splitlines()]
        self.assertEqual([r["id"] for r in lines], [1, None, 2])
        self.assertEqual(lines[1]["error"]["code"], -32700)


if __name__ == "__main__":
    unittest.main()
