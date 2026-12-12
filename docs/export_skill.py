#!/usr/bin/env python3
"""Render ORDO_SKILL.md into Notion API children; no network or credentials.

Usage: python3 docs/export_skill.py > /tmp/ordo-skill-blocks.json
Use the existing page recorded in docs/README.md; do not append duplicate content.
"""
import json
from pathlib import Path
import re
import sys


def rich(text):
    # Limited inline Markdown: retain literal backslashes inside backtick code.
    result = []
    for part in re.split(r"(`[^`]*`)", text):
        code = part.startswith("`") and part.endswith("`")
        value = part[1:-1] if code else part
        for i in range(0, len(value), 1000):
            item = {"type": "text", "text": {"content": value[i:i + 1000]}}
            if code:
                item["annotations"] = {"code": True}
            result.append(item)
    # 1,000 scalars fit in 2,000 UTF-16 units, including emoji.
    return result or [{"type": "text", "text": {"content": ""}}]


def block(kind, text, **extra):
    return {"object": "block", "type": kind,
            kind: {"rich_text": rich(text), **extra}}


def render(source):
    lines = source.splitlines()
    result = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if not line or line.startswith("# "):
            i += 1
        elif line.startswith("## "):
            result.append(block("heading_2", line[3:]))
            i += 1
        elif line.startswith("> "):
            result.append(block("callout", line[2:], icon={"type": "emoji", "emoji": "📘"}))
            i += 1
        elif line.startswith("```"):
            lang = line[3:]
            body = []
            i += 1
            while i < len(lines) and lines[i] != "```":
                body.append(lines[i])
                i += 1
            if i == len(lines):
                raise ValueError("Unclosed code fence")
            result.append(block("code", "\n".join(body), language="shell" if lang == "sh" else "plain text"))
            i += 1
        elif line.startswith("| "):
            rows = []
            while i < len(lines) and lines[i].startswith("| "):
                cells = [s.strip().replace(r"\|", "|") for s in re.split(r"(?<!\\)\|", lines[i])[1:-1]]
                if not all(re.fullmatch(r":?-+:?", c) for c in cells):
                    rows.append({"object": "block", "type": "table_row", "table_row": {"cells": [rich(c) for c in cells]}})
                i += 1
            width = len(rows[0]["table_row"]["cells"])
            if any(len(row["table_row"]["cells"]) != width for row in rows):
                raise ValueError("Unequal table row widths")
            result.append({"object": "block", "type": "table", "table": {"table_width": width, "has_column_header": True, "has_row_header": False, "children": rows}})
        else:
            paragraph = [line]
            i += 1
            while i < len(lines) and lines[i] and not lines[i].startswith(("#", "> ", "```", "| ")):
                paragraph.append(lines[i])
                i += 1
            result.append(block("paragraph", "\n".join(paragraph)))
    return result


if __name__ == "__main__":
    source = Path(__file__).with_name("ORDO_SKILL.md").read_text(encoding="utf-8")
    json.dump(render(source), sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
