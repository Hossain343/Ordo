# Ordo Compiler & Runtime

A zero-dependency Rust compiler and checked runtime for Ordo (`.od`), with a portable C11 backend and a VS Code language extension.

## AI language reference

See the comprehensive [Ordo AI Coding Skill & Language Reference](../docs/ORDO_SKILL.md) for exact grammar, types, hardware/capture semantics, anti-patterns, and three verified complete examples. [Publication details](../docs/README.md) include the matching Notion page and manual synchronization workflow.

## Build and run

Run the commands below from this `compiler/` directory (`cd compiler` from the repository root).

Requires **Rust 1.85+**. Backend integration tests also require a C11 compiler (`cc`, or set `CC` to its executable path).

```sh
cargo build --release
cargo run -- run examples/telemetry_node.od
cargo run -- check examples/telemetry_node.od
cargo run -- ast examples/telemetry_node.od
cargo run -- emit-c examples/telemetry_node.od > telemetry.c
cc -std=c11 -Wall -Wextra -Werror -pedantic-errors telemetry.c -o telemetry
./telemetry
```

`run` checks the entire program before executing. Program output streams to stdout; hardware traces and source-located diagnostics go to stderr. `check` never touches hardware or sleeps. `ast` parses without type-checking, useful when debugging invalid programs. Invalid commands/files/programs exit nonzero. `--help` shows usage.

The CLI and generated host simulator perform real sleeps by default. For deterministic tests without waiting:

```sh
ORDO_VIRTUAL_TIME=1 cargo run -- run examples/telemetry_node.od
cc -std=c11 -DORDO_VIRTUAL_TIME telemetry.c -o telemetry
```

Host C real-time sleep uses standard C11 `<threads.h>` / `thrd_sleep`; use virtual time on host platforms without C11 threads. Real-device builds use the external HAL instead.

## Language

Statements are newline-separated. `//` starts a line comment, except within strings. Variable names are ASCII letters/underscores followed by letters/digits/underscores, strictly surrounded by `$`.

```ordo
set $speed$ : u8 = 42
set $pending$ : u32
$speed$ = $speed$ + 1
set $speed$ = 10 // shorthand reassignment; does not declare a variable
```

Types: `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64`, `f32`, `f64`, `bool`, `str`, `ptr`, `void`. `void` is only valid as a function result. Uninitialized variables cannot be read. Redeclaring in the same scope is an error; nested blocks can shadow outer names or update them through assignment.

- Integers include decimal and `0x` hex, with strict declared-type bounds. Expressions use checked signed-magnitude intermediates up to `u64::MAX` in either direction; there is no integer wraparound. Division truncates toward zero; remainder has the dividend's sign. Division/remainder by zero and overflow are errors.
- Floating literals support decimal points and exponents. Computation uses finite `f64` intermediates; `f32` rounds and range-checks at storage, argument, and return boundaries. Floats print with six fractional digits in both backends.
- Numeric literals adopt a compatible destination/operand type. Integer variables widen implicitly only when the destination covers their entire range (for example `u8` to `u32`); `f32` can widen to `f64`. Binary expressions choose a lossless common operand type. Narrowing, float-to-integer conversions, and mixed signed/unsigned operands without such a common type are rejected. Dynamic values are range-checked again at storage/call/hardware boundaries.
- `true`/`false` and `on`/`off` are boolean values; bool values can bind to integer destinations as 1/0. GPIO writes accept bool or an integer 0/1 (other values fail). GPIO reads produce `u8`, capturable as `u8` or `bool`.
- `ptr` is a checked unsigned 64-bit bus address. `null` represents zero in pointer/numeric address contexts. It never dereferences host memory.
- Strings support UTF-8, `\n`, `\t`, `\"`, and `\\`; string equality compares contents. Strings are immutable; concatenation is not defined.
- Whole-number duration literals `50ms`, `1s`, `100us` normalize to microseconds. Bare integer sleeps are also microseconds. Duration overflow and unknown units are errors.
- Precedence, strongest first: unary `- !`; `* / %`; `+ -`; `< > <= >=`; `== !=`; `&&`; `||`. Binary operators associate left-to-right. Parentheses override precedence. `&&`/`||` short-circuit; operands and function arguments evaluate left-to-right.

### Blocks and functions

```ordo
[fn] double($n$ : u32) -> u32
    return $n$ * 2
[/fn]
[fn] hello()
    print "hello"
    return
[/fn]

set $count$ : u32 = 0
[while] $count$ < 3
    print double($count$)
    $count$ = $count$ + 1
[/while]
[loop]
    [if] $count$ == 3
        break
    [else]
        continue
    [/if]
[/loop]
call hello()
```

Conditions must be `bool`. `[else]` is optional, nesting is supported, and tags must pair exactly. `[loop]` is an unconditional loop; `break` and `continue` target the nearest loop. Definitions are top-level, allow forward references and recursion, and default to `void` when no `-> type` is given. Parameters and locals are function-local, while functions can read and update top-level variables declared before the function definition. Locals and parameters may shadow globals. Initialize globals before calling functions that use them; forward calls occurring before global initialization are guarded at runtime. Definite-initialization checking is conservative within a function, not an interprocedural effect analysis (a call is not assumed to initialize an outer variable). Non-void functions must demonstrably return on every path (conservative return analysis recognizes explicit returns, both conditional branches, and capture blocks). `return` propagates through nested blocks. The checker conservatively merges definite-initialization state across conditionals and does not assume loops execute.

### Commands and output captures

| Command | Result / effect |
| --- | --- |
| `print expr` | Print value followed by newline |
| `pin_write pin state` | Set GPIO 0–255; returns void |
| `pin_read pin` | Read GPIO as `u8`; unwritten pins are low |
| `sleep duration` | Advance checked microsecond timer; optionally wait |
| `mem_read address` | Read `u32`; unwritten memory is zero |
| `mem_write address value` | Write `u32`; alias `memory_write` |
| `call name(args)` | Invoke function; result can be captured |

Hardware arguments are whitespace-separated expressions, not comma-separated. Parenthesize a negative second argument so it cannot be parsed as subtraction from the first. Memory addresses must be four-byte aligned. The simulated sparse memory bus holds up to 1,024 distinct words; updating existing addresses does not consume a new slot.

```ordo
pin_write 4 on
pin_read 4 [out]
    set $raw_pin$ : u8 // first uninitialized declaration binds the result
    print $raw_pin$
[/out]

set $last$ : u8
pin_read 4
[out]
    $last$ = _out
    print _out == 1
[/out]
```

Only `pin_read`, `mem_read`, and non-void `call` results can be captured. The `[out]` tag can be inline or follow the command on a new line (blank lines are tolerated). `_out` is lexically available throughout the capture body, and nested captures restore the enclosing binding on exit. Functions cannot access a caller's `_out`.

The **first** uninitialized `set $name$ : type` in the body binds the command result automatically: if a matching name already exists, its type must match and that slot is updated; otherwise a capture-local variable is declared. `$existing$ = _out` and `set $existing$ = _out` also update existing variables and can compute with `_out`. New capture-local declarations do **not** escape the block: predeclare an outer variable when a value is needed afterward. Remaining statements execute sequentially and can return, break, or continue normally. Capturing a void result is an error.

## Native / ESP32 / bare-metal integration

`emit-c` emits self-contained, allocation-free standard C11 with checked values, immutable string literals, prototypes for forward/recursive calls, and `int ordo_main(void)`. Its default `main` calls `ordo_main`. There are no Rust, npm, third-party library, or SDK dependencies in generated code.

For an embedded target, compile generated C separately with **`-DORDO_EXTERNAL_HAL -DORDO_NO_MAIN`**. Supply these functions in your SDK-specific adapter:

```c
#include <stdbool.h>
#include <stdint.h>
uint8_t ordo_pin_read(uint8_t pin);              /* return 0 or 1 */
void ordo_pin_write(uint8_t pin, bool state);
uint32_t ordo_mem_read(uint64_t address);
void ordo_mem_write(uint64_t address, uint32_t value);
void ordo_sleep(uint64_t microseconds);
int ordo_main(void);
```

Your ESP-IDF `app_main` or firmware entrypoint calls `ordo_main()`. Map those five functions to GPIO, delay, and permitted register/RAM operations for your particular board. Validate address and pin permissions in that adapter; Ordo never automatically maps arbitrary source pointers to hardware. Hardware builds still require a C library providing formatted I/O, memory comparison, finite floating-point checks, and error exit handling. This is not a `no_std` Rust firmware runtime or an ESP-IDF SDK replacement. `tests/fixtures/external_hal.c` verifies the adapter ABI without an SDK; **no physical ESP32 board or cross-toolchain validation is claimed**.

## Architecture and safety

- `token.rs`: tokens, UTF-8 byte spans, one-based Unicode-scalar line/column diagnostics.
- `lexer.rs`: comments, delimiters, escaped strings, checked numbers and duration normalization.
- `ast.rs`, `parser.rs`: typed nodes, precedence parser, recursive tag matching.
- `typeck.rs`: function signatures, lexical scopes, definite initialization, return/type/range validation.
- `value.rs`: checked numeric/conversion semantics shared by static constant evaluation and execution.
- `interpreter.rs`: bounded tree walker, return/break/continue propagation, optional streaming writer.
- `hal.rs`: replaceable Rust `Hal` trait, deterministic `SimHal`, logs and optional real-time sleeps.
- `codegen_c.rs`, `runtime_c.h`: portable checked C lowering with explicit evaluation order and matching execution guards.

Parsing limits recursive nesting and expression-tree depth to 128. Execution limits active expression/block frames to 64, calls to 128 (the frame guard normally triggers first), and steps to 1,000,000, preventing runaway scripts and host stack overflow. The Rust interpreter's step limit is configurable. These execution limits are deliberate safeguards, not an unbounded firmware scheduler. Real-time sleep duration is intentionally controlled by the program; use virtual time for untrusted scripts. The library is not a security sandbox: custom HALs and writers are host capabilities.

Rust `Interpreter::default()` uses virtual-time `SimHal`, collects output in `output`, and records events in `hal.logs`; the CLI configures real time and live stdout/stderr writers. Reusing an interpreter clears script scopes/output/budgets, while HAL state/logs persist. Code generation rechecks its input AST. Runtime failures return diagnostics in Rust and exit nonzero in generated C.

## Verify

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo test --release --locked
cd ../vscode-extension && npm ci --ignore-scripts && npm test
```

Tests cover all primitives and boundaries, lexing/spans/escapes, malformed input, nesting/resource guards, scope and initialization failures, functions and recursion, captures, loops, HAL state/alignment/capacity/timers, CLI modes, and generated-C/interpreter stdout + HAL-trace parity. Generated C is compiled with strict C11 warnings as errors; external-HAL linking is tested separately. GitHub Actions runs debug/release Rust verification and editor tests.

See [`../vscode-extension/README.md`](../vscode-extension/README.md) for installation and **Ordo Obsidian**. Repository licensing has not been inferred; establish a license before redistribution.
