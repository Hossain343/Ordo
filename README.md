# Ordo

Ordo is a hardware-oriented programming language using `.od` source files.

## Repository layout

- **[`compiler/`](compiler/)** — zero-dependency Rust compiler, checked interpreter, portable C11 backend, examples, and tests. See the [compiler guide](compiler/README.md) for language semantics and hardware integration.
- **[`vscode-extension/`](vscode-extension/)** — syntax highlighting, editor configuration, and the Ordo Obsidian theme. See the [extension guide](vscode-extension/README.md) for installation.

## AI coding reference

Use [`docs/ORDO_SKILL.md`](docs/ORDO_SKILL.md) for the implementation-backed language reference, verified examples, and anti-pattern checklist. [Publication details](docs/README.md) link the matching Notion Skill page.

## Compiler quickstart

Requires Rust 1.85+. Tests for the C backend also require a C11 compiler (`cc`, or set `CC`). From the repository root:

```sh
cd compiler
cargo test --locked
cargo run -- run examples/telemetry_node.od
cargo run -- check examples/telemetry_node.od
cargo run -- ast examples/telemetry_node.od
cargo run -- emit-c examples/telemetry_node.od > telemetry.c
cc -std=c11 telemetry.c -o telemetry
./telemetry
```

The CLI uses simulated GPIO and memory, with real sleeps. Set `ORDO_VIRTUAL_TIME=1` to skip waiting. Generated C supports board-specific HAL adapters; physical ESP32 deployment requires SDK integration.

## VS Code quickstart

From the repository root on macOS/Linux (destination must not already exist):

```sh
mkdir -p "$HOME/.vscode/extensions" && ln -s "$PWD/vscode-extension" "$HOME/.vscode/extensions/ordo-lang"
```

Reload VS Code, open `compiler/examples/telemetry_node.od`, and optionally select the **Ordo Obsidian** color theme. Windows installation instructions are in the extension guide.
