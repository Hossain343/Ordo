# Ordo AI Skill publication

- **Canonical source:** [ORDO_SKILL.md](ORDO_SKILL.md)
- **Notion:** [Ordo (.od) — AI Language Skill & Compiler Reference](https://app.notion.com/p/Ordo-od-AI-Language-Skill-Compiler-Reference-4345e37207c481d88a6ff8ba3866b4d6)
- **Published:** 2026-12-12, against compiler source at `02f3773`.
- **Published source SHA-256:** `3675ee9d11b03073082699dba384fabc41a9a50b4cf5673bf9f5802c55cc821b`
- **Manifest:** [skill-publication.json](skill-publication.json)

The Notion page uses native headings, callouts, tables, and plain-text Ordo code blocks (Notion has no Ordo lexer). Its page title supplies the Markdown H1. Paragraph text and code are the same reference content; backticks around literal escapes become inline-code formatting, and escaped table pipes become literal pipes. This is a synchronized publication snapshot, **not automatic two-way synchronization**. The checksum identifies the published Git source, not a live digest fetched from Notion.

## Revalidate and republish

1. Edit the canonical Markdown and corresponding `compiler/examples/skill/*.od` files together. Positive `ordo` fences must be standalone programs; `text` fences are explicitly non-executable grammar templates.
2. From `compiler/`, run `cargo test --locked`, plus CLI `check` and virtual-time `run` for each changed example. Test output/HAL expectations are in `compiler/tests/skill_reference.rs`.
3. From the root, run `python3 docs/export_skill.py > /tmp/ordo-skill-blocks.json`. The standard-library-only renderer preserves source order and Notion rich-text size limits. It makes **no network requests** and handles no credentials.
4. Use the connected Notion integration to update the **existing page** recorded in the manifest. Update matching blocks or explicitly replace this generated page's body; do not append a second copy. Send at most 100 top-level children per request and preserve table rows/code strings. Respect any user edits before replacing content.
5. Read the page back, including table children and code blocks, and compare with the rendered payload. Only after publication succeeds, refresh `source_sha256`, implementation revision, publication date, and block count in the manifest and this index. Do not imply Notion changed merely because Git changed.
6. Run `python3 -m unittest discover -s docs -p 'test_*.py'`, then commit and push the same revision. CI verifies the source checksum, renderer, executable fences, and byte-identical example copies. CI cannot detect independent remote Notion edits without authenticated reads.

No Notion credentials are stored in Git. The page was saved privately to the connected workspace; it was not made public on the web.
