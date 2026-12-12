# Ordo for Visual Studio Code

Syntax highlighting and language-aware editing for **Ordo** (`.od`), with the optional **Ordo Obsidian** dark theme. Works with VS Code 1.85 and later. This declarative extension executes no code and requires no runtime or external service.

## Install locally

Run this from the repository root on macOS/Linux (the destination must not already exist):

```sh
mkdir -p "$HOME/.vscode/extensions" && ln -s "$PWD/vscode-extension" "$HOME/.vscode/extensions/ordo-lang"
```

Windows PowerShell, from the repository root (the destination must not already exist):

```powershell
New-Item -ItemType Directory -Force "$env:USERPROFILE\.vscode\extensions" | Out-Null; Copy-Item -Recurse .\vscode-extension "$env:USERPROFILE\.vscode\extensions\ordo-lang"
```

Run **Developer: Reload Window**, then open `vscode-extension/examples/example.od`. Select **Ordo** in the language mode picker if necessary. Choose **Preferences: Color Theme → Ordo Obsidian** for the custom palette; standard TextMate scopes also support other themes. For SSH, WSL, or containers, install in the environment hosting the workspace.

## Features

- `//` comments; escaped double-quoted strings; `$variable$` identifiers with separately colored delimiters.
- Every primitive type: `u8/u16/u32/u64`, `i8/i16/i32/i64`, `f32/f64`, `bool`, `str`, `ptr`, `void`.
- Control tags `[if]`, `[else]`, `[loop]`, `[while]`, `[fn]`, `[out]` and their supported closing tags. Both inline and next-line `[out]` are highlighted and indented.
- Declaration/output and loop-control keywords, implicit `_out` bindings, hardware and memory commands, constants, hexadecimal/decimal numbers, durations (`ms`, `s`, `us`), arithmetic/comparison/logical operators.
- Comment toggling, bracket matching, folding markers, auto-closing/surrounding `[]`, `()`, `""`, `$$`, and tag-aware indentation/outdent.

Indentation applies when entering a new line after a tag or typing a closing tag. Square-bracket auto-closing supplies `]`, not a full closing control tag. Strings and comments suppress auto-closing. Folding markers cover standalone block tags; inline tags can also fold using VS Code's indentation folding.

This is a lexical editor extension, not a compiler, formatter, debugger, or language server. The example demonstrates the supplied language specification; no compiler validation is claimed.

## Develop and verify

```sh
cd vscode-extension
npm ci
npm test
npm run package -- --allow-missing-repository
```

Tests parse all configuration JSON, tokenize examples with VS Code's TextMate/Oniguruma engine, verify all specified scopes and lexical precedence, and exercise indentation rules. Packaging produces `ordo-lang-1.0.0.vsix`, installable using **Extensions: Install from VSIX**. Development dependencies are not shipped. No license has been inferred for this repository; establish licensing before public distribution.
