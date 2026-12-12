"""Offline publication checks; Notion authentication is not needed in CI."""
import hashlib
import json
from pathlib import Path
import unittest
from export_skill import render, rich

HERE = Path(__file__).parent


class SkillPublicationTests(unittest.TestCase):
    def test_published_source_checksum(self):
        meta = json.loads((HERE / "skill-publication.json").read_text())
        self.assertEqual(meta["source_sha256"], hashlib.sha256((HERE / "ORDO_SKILL.md").read_bytes()).hexdigest())

    def test_complete_render_and_table_shape(self):
        blocks = render((HERE / "ORDO_SKILL.md").read_text())
        meta = json.loads((HERE / "skill-publication.json").read_text())
        self.assertEqual(len(blocks), meta["rendered_top_level_blocks"])
        self.assertEqual(sum(b["type"] == "heading_2" for b in blocks), 12)
        self.assertEqual(sum(b["type"] == "code" for b in blocks), 8)
        tables = [b["table"] for b in blocks if b["type"] == "table"]
        self.assertEqual([len(t["children"]) for t in tables], [15, 9, 9, 11])
        self.assertEqual(tables[1]["children"][-1]["table_row"]["cells"][1][0]["text"]["content"], "||")
        for table in tables:
            for row in table["children"]:
                self.assertEqual(len(row["table_row"]["cells"]), table["table_width"])

    def test_inline_escapes_and_utf16_limits(self):
        result = rich(r'Escapes: `\n`, `\"`, `\\`.')
        self.assertEqual("".join(r["text"]["content"] for r in result), r'Escapes: \n, \", \\.')
        self.assertEqual(sum(bool(r.get("annotations", {}).get("code")) for r in result), 3)
        for part in rich("📘" * 5001):
            self.assertLessEqual(len(part["text"]["content"].encode("utf-16-le")) // 2, 2000)

    def test_unclosed_fence_is_rejected(self):
        with self.assertRaises(ValueError):
            render("```ordo\nprint 1")


if __name__ == "__main__":
    unittest.main()
