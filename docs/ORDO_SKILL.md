# Ordo (.od) — AI Language Skill & Compiler Reference

> When writing or reviewing .od files for the Ordo language, strictly adhere to the grammar, type system, and hardware semantics defined in this Skill. Never invent syntax from C, Python, or Rust.

Implementation reference: compiler/ at commit 02f3773. Documentation revision: 2026-12-12. This is a reference to the implemented language, not a promise of bug-free output or hardware safety. Run the checker and tests for every change.

## 1. Identity, authority, and workflow

Ordo is the case-sensitive .od language implemented by this repository's Rust crate ordo 0.1.0. The actual lexer, parser, type checker, value operations, and HAL are the authority. This document describes that implementation, not hypothetical features. Activate this Skill when generating, editing, reviewing, or debugging .od source. Preserve the file's hardware intent; do not invent device registers, SDK functions, protocols, casts, or imports.

> Important correction: “Ordo has no implicit coercion” is NOT true of this compiler. Prefer matching declared types, but use the exact checked conversions in section 3. Never silently narrow a typed integer variable or assume Python-style truthiness.

Work from compiler/: cargo run -- check examples/skill/01_gpio_blink.od validates syntax and static types; ORDO_VIRTUAL_TIME=1 cargo run -- run examples/skill/01_gpio_blink.od also executes against simulated hardware without waiting. Repeat for all changed scripts. check cannot prove all dynamic ranges, divisions, loop termination, global initialization effects, or hardware permissions. ast only parses; it does not type-check. emit-c checks before producing C.

## 2. File format and lexical rules

Use UTF-8 .od files. ASCII space, tab, and carriage return are skipped; LF terminates a line. CRLF works; a bare CR is not a statement terminator. Blank lines are accepted. Indentation has no semantic meaning: use four spaces per nesting level for readability. Canonical style puts each statement and block header/closer on its own line. The parser also recognizes a block tag as a statement boundary; do not depend on compact adjacent-tag formatting. There are no semicolons, braces, indentation-defined blocks, or line-continuation tokens.

Only // line comments are supported, through the next LF or EOF. Inside a string, // is literal text. There are no /* block comments */ or # comments. Keywords, types, identifiers, and tags are case-sensitive. Tags must be contiguous, for example [if] and [/if], never [ if ], [/ if], or [/else].

Every ordinary variable token is $name$, with inner name matching [A-Za-z_][A-Za-z0-9_]*. Examples: $speed$, $node_id$, $raw_pin$. No spaces or Unicode letters inside the delimiters. Missing either $ causes a lexer/parser error or makes the word parse as something other than a variable. $_out$ is an ordinary, distinct variable, NOT the implicit _out. Function names are bare ASCII identifiers of the same inner-name form; parameters still require $ delimiters. Constants and the implicit _out are not ordinary variable identifiers.

Strings use double quotes, allow UTF-8 contents, and support exactly these backslash escapes: `\n`, `\t`, `\"`, `\\`. No single-quoted strings, interpolation, raw strings, \r/\u/\x escapes, or literal LF inside a string. A $ inside a string is literal text. Diagnostics use one-based Unicode-scalar line/column positions; token spans also preserve UTF-8 byte offsets and exclusive end positions.

Integer literals are decimal digits or 0x/0X followed by hexadecimal digits. Their magnitude must fit u64 before unary minus is applied. Float forms are digits.digits, digits e/E exponent, or both, with an optional exponent sign; examples: 3.14, 1e3, 1.5E-2. No .5, 3., numeric separators, binary/octal notation, type suffixes, NaN, or infinity literals. Durations are whole decimal digits immediately followed by lowercase us, ms, or s; 50ms = 50000 microseconds. No 1.5ms or 1e3ms. Duration multiplication is checked against u64; durations become integer values, not a separate type.

## 3. Types, conversions, and variable lifecycle

| Type | Valid stored range / value | Literal or use |
| --- | --- | --- |
| u8 | 0 to 255 | 42, 0xFF |
| u16 | 0 to 65535 | 1000 |
| u32 | 0 to 4294967295 | Memory word type |
| u64 | 0 to 18446744073709551615 | Timer/microsecond storage |
| i8 | -128 to 127 | -42 |
| i16 | -32768 to 32767 | -1000 |
| i32 | -2147483648 to 2147483647 | -100000 |
| i64 | -9223372036854775808 to 9223372036854775807 | -9223372036854775808 |
| f32 | Finite IEEE-754 binary32; max magnitude about 3.402823466e38 | 3.14; smallest positive subnormal about 1.401298464e-45 |
| f64 | Finite IEEE-754 binary64; max magnitude about 1.7976931348623157e308 | 1.5e2; smallest positive subnormal about 4.9406564584124654e-324 |
| bool | true or false | true/false; on/off are boolean aliases |
| str | Immutable UTF-8 string | "sensor ready" |
| ptr | 0 to 18446744073709551615; unsigned bus address | 0x3FF44004, null |
| void | No value | Function result only; never variable or parameter |

Storage/argument/return conversion rounds f32; finite f64 intermediates are used for floating calculations. Underflow may round to zero; overflow to a non-finite result is an error. Floating output has six fractional digits. Integers print in decimal, bool as true/false, strings as their contents, and literal null as null. A stored null pointer is integer zero and prints 0. print adds a newline; strings may contain additional escaped newlines.

Exact variable syntax (templates, not complete programs):

```text
set $name$ : type = expression
set $name$ : type
$name$ = expression
set $name$ = expression
```

The last form reassigns an existing variable; it is NOT type inference or a declaration. Types are mandatory for new variables. Outside the special first capture statement, a typed set is a declaration: duplicate names in the same scope are errors, and an inner declaration can shadow an outer variable. An initializer is checked before the new binding is installed, so a shadowing initializer can read an initialized outer name. All variables are mutable. Uninitialized declarations have no readable default value.

The checker rejects undeclared/uninitialized reads. Both branches of if must initialize an outer variable before it is considered initialized afterward; a missing else counts as an uninitialized path. Loops are not assumed to run, even [loop]. Blocks for if branches, loop bodies, functions, and out have local declarations, and assignments update the nearest existing binding. Loop body locals are fresh each iteration. Function-side effects are not used to prove a caller's variable initialized.

Exact compatibility rules: identical types are accepted. An integer variable widens only when the destination's full range contains the source type's full range; this includes ptr as an unsigned 64-bit integer type. Thus u8 to u32 and u8 to i16 work; u32 to u8 and u64 to i64 do not. f32 to f64 works; nonconstant f64 to f32 does not. Nonconstant integer variables do not implicitly convert to floats. Constant expressions are instead checked using their evaluated value: an in-range integer constant can bind to a narrower integer or a float; a finite float constant can bind to f32/f64 but never an integer. No explicit cast syntax exists.

Bool values can convert to integer destinations as 0/1. Integer values can convert to bool only if their runtime value is 0 or 1; constants outside that range fail check, dynamic values fail run. Literal null is treated as zero for integer destinations and numeric operations, not as bool or str. A stored ptr value can convert to bool only when 0/1. These are conversion-boundary exceptions, NOT truthiness: if/while, !, &&, and || require expressions whose static type is bool. Bool is not an arithmetic operand merely because bool-to-integer storage is supported.

## 4. Expressions and exact operator behavior

| Priority, strongest first | Operators | Rule |
| --- | --- | --- |
| Group/call | (expression), name(args) | Function arguments use commas |
| Unary | - ! | Numeric negation; bool negation; no unary + |
| Multiplicative | * / % | % requires integer operands |
| Additive | + - | Numeric only; no string concatenation |
| Ordering | < > <= >= | Compatible numeric operands only |
| Equality | == != | Compatible numeric operands, or same non-void type |
| Logical AND | && | bool only; short-circuits |
| Logical OR | \|\| | bool only; short-circuits |

Binary operators associate left-to-right. Calls/operands evaluate left-to-right. Assignment = is a statement, not an expression. Do not invent +=, ++, **, bitwise operators, and/or/not, chained-comparison semantics, or ternary syntax. Write two comparisons joined by &&, rather than a < b < c. Strings support == and !=, not ordering. Parentheses group expressions; they do not turn hardware commands into value-returning function expressions.

For two numeric operands, the checker first gives an untyped integer constant the other operand's type, then tries identical types or a lossless widening common type; a constant floating operand can also adopt a nonconstant operand's compatible type. It range-checks constants in that chosen type. Hence a u8 variable + 256 fails check instead of widening the literal automatically. u8 + u32 can use u32; u64 + i64 has no lossless common operand type and fails. These checks do not automatically insert a cast at each arithmetic node.

Integer arithmetic uses checked intermediates with magnitude at most 18446744073709551615 in either sign, independent of the variable's storage width. A computed u8 expression may temporarily exceed 255; storing/passing/returning to u8 range-checks again. No wrapping or saturation. Integer division truncates toward zero; remainder has the dividend's sign. Divide/modulo by zero and intermediate overflow are errors. Finite floating calculations use f64 until a conversion boundary. Constant evaluation can report these errors during check; dynamic values defer them to run. A statically short-circuited operand is still type/name-checked but its arithmetic is not evaluated.

## 5. Blocks, loops, functions, and scopes

Use the following exact forms. Metavariables in these templates must be replaced; this text block is not executable source. No braces or Python-style block colons. The colons in variable/parameter declarations are required and are not block delimiters.

```text
[if] bool_expression
    statements
[else]
    statements
[/if]

[while] bool_expression
    statements
[/while]

[loop]
    statements
    break
[/loop]

[fn] name($arg$ : u32) -> u32
    return $arg$
[/fn]
[fn] action()
    return
[/fn]
call action()
set $result$ : u32 = name(42)
```

else is optional and has no separate closer. There is no elif, else-if keyword, for, counted [loop] 3, do/while, switch, or match. Nest an if inside an else to express another condition. break/continue require an enclosing loop and target the nearest one; return exits the current function through nested blocks/captures. Indentation alone never opens or closes anything. [out] must always have [/out], even when only inspecting _out.

Functions must be top-level and uniquely named, with parentheses even for zero arguments. Omitted -> type means void. Parameters require unique names and non-void types. A bare return is valid only for void functions; non-void functions need compatible return expressions and a demonstrable return on every path. The conservative return analysis recognizes explicit returns, if with both returning branches, and returning captures; it does not infer that a loop returns. A void function may fall through. Standalone invocation uses call name(args); a value-returning call can instead appear in an expression. call is not an expression prefix.

Function signatures allow forward calls, mutual recursion, and recursion, subject to runtime limits. Functions can access globals declared before their definition and update them, but do not see a caller's locals or implicit _out. Parameter/local shadowing is allowed. Initialize globals before any call that reads them; forward calls before initialization can pass check and fail run. A function assigning a global does not establish initialization in the caller's static analysis. No nested function definitions, closures, overloads, default arguments, keyword arguments, variadics, multi-return values, modules, or imports are implemented.

Reserved function names are exactly the primitive type names plus: set, print, return, call, pin_read, pin_write, mem_read, mem_write, memory_write, sleep, break, continue, true, false, on, off, null, _out. Block-name words are not all reserved by the checker, but avoid using them as function names for clarity. Dollar-delimited variable names can use such words without becoming keywords.

## 6. Hardware HAL, memory, sleep, and print

| Canonical statement | Checked input / result | Behavior |
| --- | --- | --- |
| print expression | Any non-void value; returns no capturable value | Print formatted value plus newline to stdout |
| pin_write pin state | pin compatible with u8; state compatible with bool; void | Set simulated GPIO 0–255; integer state must be 0/1 |
| pin_read pin | pin compatible with u8; result u8 | Read simulated low/high as 0/1; defaults to 0 |
| sleep duration | Compatible with u64; void | Checked microseconds; 1s = 1000000us |
| mem_read address | Compatible with ptr; result u32 | Read aligned 32-bit word; defaults to 0 |
| mem_write address value | Compatible with ptr and u32; void | Write aligned 32-bit word |
| memory_write address value | Same as mem_write | Exact alias |
| call name(args) | Function signature | Capture only if return type is non-void |

Hardware statements take whitespace-separated expressions, not comma-separated argument lists. Prefer canonical pin_write 4 on, not pin_write(4, on). If a second argument starts with unary minus, parenthesize it or the parser can consume subtraction into the first argument. Only user-defined functions are callable as expression name(args): set $x$ : u8 = pin_read(4) fails because pin_read is not a user function. Use a capture instead.

The simulated memory bus is a sparse map, NOT host RAM. Addresses must be divisible by four. At most 1024 distinct words are stored; updates do not allocate a new slot. Pins and memory persist during execution; the elapsed microsecond timer is checked for u64 overflow. No invented pin-mode, PWM, UART, SPI, I2C, UWB, network, interrupt, or sensor APIs exist. Model a device with explicitly documented, validated registers or supply a real HAL adapter; never claim illustrative addresses are a real chip's register map.

CLI run performs real sleeps by default; ORDO_VIRTUAL_TIME=1 preserves clock accounting without waiting. The Rust library's default SimHal is virtual-time. Program output goes to stdout, HAL events and diagnostics to stderr. Generated C uses a simulator by default; -DORDO_VIRTUAL_TIME skips host delays. Embedded C needs -DORDO_EXTERNAL_HAL -DORDO_NO_MAIN, five board-specific HAL functions, a C library, and a call to ordo_main(). No physical ESP32 verification is implied by simulator success.

## 7. Complete out-capture semantics

Only pin_read, mem_read, and non-void call results can be followed by a capture. Both layouts below are syntax templates. Blank lines between command and [out] are tolerated. Capturing sleep, pin_write, mem_write/memory_write, or a void function is rejected; print is not a capturable command.

```text
pin_read 4 [out]
    set $val$ : u8
    print $val$
[/out]

pin_read 4
[out]
    set $val$ : u8
    print $val$
[/out]
```

The incoming result is available as bare _out throughout the capture body. It retains the command/function result's type. Nested captures temporarily replace _out, then restore the enclosing binding. It is unavailable after [/out] and inside called functions. Inspecting/printing _out directly does not require a declaration. Statements run sequentially; return, break, and continue propagate normally.

Special automatic binding applies ONLY when the FIRST statement is exactly an uninitialized typed declaration, set $name$ : type. The incoming result must be compatible with that type. If the name already exists in any enclosing scope, the declared type must also exactly equal that existing binding's type, and the existing variable is updated. Otherwise a new capture-local, initialized variable is created. A later uninitialized declaration is ordinary and does not auto-bind. This special first statement is not the same as normal shadowing.

To update an outer variable explicitly, predeclare it, then use $existing$ = _out or set $existing$ = _out. A typed initialized set $existing$ : u8 = _out is an ordinary declaration and can shadow the outer name rather than update it. New capture variables do NOT escape the block, even at top level or function level. A u32 mem_read result cannot be captured in a u8 variable merely because the current word is small; typed narrowing is rejected. Lossless widening, such as u8 GPIO result to u32, is allowed.

This executable snippet demonstrates all three existing-target forms, nested-result calls, and direct _out use; all positive ordo fences in this document are regression-tested as standalone programs.

```ordo
set $saved$ : u8
pin_write 4 on
pin_read 4 [out]
    $saved$ = _out
    print _out == 1
[/out]
pin_read 5
[out]
    set $saved$ = _out
[/out]
[fn] read_constant() -> u8
    return 7
[/fn]
call read_constant() [out]
    set $saved$ : u8
    print $saved$
[/out]
print $saved$
```

## 8. Top 10 AI mistakes: DO versus DON'T

| # | DO | DON'T |
| --- | --- | --- |
| 1 | set $speed$ : u8 = 42 | set speed : u8 = 42; missing dollar delimiters |
| 2 | [if] true followed by [/if] | if (true) { ... } or if true: |
| 3 | Choose u32, i32, f32, bool, str | Invent int, float, double, string, auto, let, var |
| 4 | Close [/if], [/while], [/loop], [/fn], [/out] | Omit closers or invent [/else] |
| 5 | $x$ = expression for an existing name | Redeclare in the same scope, use +=, or read an uninitialized name |
| 6 | Use exact types or documented safe widening | Narrow a u32 variable to u8 or invent as u8 / (u8) casts |
| 7 | [if] $pin$ == 1 with a u8 pin value | [if] $pin$; numeric truthiness is not a bool condition |
| 8 | pin_read 4 [out] followed by a capture body and [/out] | Assign pin_read(4) as an expression or capture a void result |
| 9 | Predeclare outer targets and assign _out | Use a new capture-local variable after [/out] or write $_out$ for implicit _out |
| 10 | call report(42), or print scale(42, 2) | Standalone report(42), call as an expression prefix, or comma-separated hardware arguments |

Also do not invent arrays, indexing, objects/structs, pointer dereference, references, strings with interpolation, exceptions, try/catch, async/await, generics, include/import, packages, or a standard library. Error/threshold handling below uses explicit bool guards, messages, and a documented numeric sentinel, not exceptions. Valid syntax and static types do not prove correct device behavior.

## 9. Verified example 1: GPIO blink and while

File: compiler/examples/skill/01_gpio_blink.od. This finite program exercises simulated GPIO and both sleeps per blink. Expected stdout: three lines containing 1, then blink complete. Virtual elapsed time: 300000us; final pin 4 state: off.

```ordo
// PC-safe blink: simulated GPIO; each duration is in microseconds internally.
set $remaining$ : u8 = 3
[while] $remaining$ > 0
    pin_write 4 on
    sleep 50ms
    pin_read 4 [out]
        set $high$ : u8
        print $high$
    [/out]
    pin_write 4 off
    sleep 50ms
    $remaining$ = $remaining$ - 1
[/while]
print "blink complete"
```

## 10. Verified example 2: UWB-style sensor polling

File: compiler/examples/skill/02_sensor_polling.od. This is a deterministic register-bus simulation, NOT a real UWB driver. Each poll seeds the next reading. The first typed capture statement updates the predeclared outer target. Expected stdout: 1250, 1260, 1270, 1270 on separate lines. Virtual elapsed time: 300us; final range register: 1280; status register: 1.

```ordo
// Illustrative sensor register map, NOT an actual UWB driver or device map.
set $range_register$ : ptr = 0x1000
set $status_register$ : ptr = 0x1004
set $poll$ : u8 = 0
set $last_range$ : u32 = 0
memory_write $range_register$ 1250
[while] $poll$ < 3
    mem_read $range_register$
    [out]
        set $last_range$ : u32
        [if] $last_range$ > 0 && $last_range$ <= 5000
            print $last_range$
            mem_write $status_register$ 1
        [else]
            print "invalid sensor reading"
            mem_write $status_register$ 0
        [/if]
    [/out]
    memory_write $range_register$ $last_range$ + 10
    $poll$ = $poll$ + 1
    sleep 100us
[/while]
print $last_range$
```

## 11. Verified example 3: modular telemetry and threshold handling

File: compiler/examples/skill/03_modular_telemetry.od. The scaling function rejects raw inputs above 1000 or gains above 100 before multiplication, so its accepted product fits u32. It returns the documented sentinel 0 on invalid input; 0 is also a legitimate scaled reading, so applications needing distinct error identity must carry separate state. Expected stdout lines: 60, ok, 90, alert, 120, alert, error: input out of range, 0. Virtual elapsed time: 3000us; final memory word at 0x2000: 60.

```ordo
// Modular means functions in one file: imports/modules are not implemented.
[fn] scale($raw$ : u32, $gain$ : u32) -> u32
    [if] $raw$ > 1000 || $gain$ > 100
        print "error: input out of range"
        return 0
    [/if]
    return $raw$ * $gain$
[/fn]
[fn] over_threshold($value$ : u32) -> bool
    return $value$ >= 80
[/fn]
[fn] report($value$ : u32)
    [if] over_threshold($value$)
        print "alert"
    [else]
        print "ok"
    [/if]
    return
[/fn]
set $address$ : ptr = 0x2000
set $sample$ : u32 = 30
set $round$ : u8 = 0
[while] $round$ < 3
    memory_write $address$ $sample$
    mem_read $address$ [out]
        set $raw$ : u32
        call scale($raw$, 2)
        [out]
            set $scaled$ : u32
            print $scaled$
            call report($scaled$)
        [/out]
    [/out]
    $sample$ = $sample$ + 15
    $round$ = $round$ + 1
    sleep 1ms
[/while]
print scale(1001, 2)
```

## 12. Verification contract, limits, and publication sync

From compiler/, run the following for each of 01_gpio_blink, 02_sensor_polling, and 03_modular_telemetry. Replace NAME with that exact filename stem. The shell template is not Ordo source.

```sh
cargo run -- check examples/skill/NAME.od
ORDO_VIRTUAL_TIME=1 cargo run -- run examples/skill/NAME.od
cargo run -- emit-c examples/skill/NAME.od > /tmp/NAME.c
cc -std=c11 -DORDO_VIRTUAL_TIME /tmp/NAME.c -o /tmp/NAME
/tmp/NAME
cargo test --locked
```

The three example files are byte-identical to their code fences. Documentation regression tests compile/run every positive ordo fence, assert the examples' exact output/HAL state, and check selected rejected anti-patterns. Syntax templates use text fences and deliberately contain placeholders; DON'T table cells are deliberately invalid. Compiler/runtime testing does not test every sentence, guarantee absence of bugs, or establish real hardware safety. Re-run the CLI and tests whenever source or this reference changes.

Limits enforced by the current engine: parser recursive nesting and expression-tree depth 128; active runtime expression/block frames 64; call depth 128 (the frame guard normally fires first); default step budget 1000000. Infinite loops and deep recursion can fail with a source-located diagnostic, not run indefinitely. The library step limit is configurable. Sleep duration is program-controlled; use virtual time for untrusted code. Runtime errors are fatal diagnostics, not catchable language values.

Canonical reference: docs/ORDO_SKILL.md. The Notion page is a rendered publication of this same content, not an automatically connected live editor. docs/README.md records the page URL and publication checksum; use docs/export_skill.py to regenerate Notion block payloads after reviewing a change. Revalidate examples, replace/update the existing Notion page content in order, verify it, refresh the checksum, then commit/push the same revision. Never claim a changed Git document has automatically updated Notion.
