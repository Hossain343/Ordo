use ordo::{
    ast::Type,
    compile,
    hal::{Hal, SimHal},
    interpreter::Interpreter,
    lexer::lex,
    parse_source,
    token::TokenKind as K,
    value::Value,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
fn run(s: &str) -> Interpreter {
    let p = compile(s).unwrap();
    let mut i = Interpreter::default();
    i.run(&p).unwrap();
    i
}
fn rejected(s: &str, part: &str) {
    let e = compile(s).unwrap_err();
    assert!(e.to_string().contains(part), "{s}\n{e}; expected {part}");
    assert!(e.span.line > 0 && e.span.column > 0);
}
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "ordo-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn native(s: &str) -> std::process::Output {
    let p = compile(s).unwrap();
    let c = ordo::codegen_c::emit(&p).unwrap();
    let dir = Temp::new();
    let file = dir.0.join("program.c");
    let bin = dir.0.join("program");
    fs::write(&file, c).unwrap();
    let result = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args([
            "-std=c11",
            "-pedantic-errors",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-DORDO_VIRTUAL_TIME",
        ])
        .arg(&file)
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("a C11 compiler is required for backend tests (set CC)");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Command::new(bin).output().unwrap()
}
fn parity(s: &str) {
    let i = run(s);
    let c = native(s);
    assert!(c.status.success(), "{}", String::from_utf8_lossy(&c.stderr));
    let output = if i.output.is_empty() {
        String::new()
    } else {
        format!("{}\n", i.output.join("\n"))
    };
    assert_eq!(String::from_utf8(c.stdout).unwrap(), output);
    let logs = if i.hal.logs.is_empty() {
        String::new()
    } else {
        format!("{}\n", i.hal.logs.join("\n"))
    };
    assert_eq!(String::from_utf8(c.stderr).unwrap(), logs);
}

#[test]
fn lexer_positions_and_unicode() {
    let ts = lex("// comment\r\nprint \"é\" $x$\n").unwrap();
    assert_eq!(ts[0].kind, K::Newline);
    assert_eq!((ts[1].span.line, ts[1].span.column), (2, 1));
    assert_eq!((ts[3].span.line, ts[3].span.column), (2, 11));
    assert_eq!((ts[3].span.end_line, ts[3].span.end_column), (2, 14));
    assert_eq!((ts[0].span.end_line, ts[0].span.end_column), (2, 1));
    assert_eq!(
        &"// comment\r\nprint \"é\" $x$\n"[ts[3].span.start..ts[3].span.end],
        "$x$"
    );
}
#[test]
fn lexer_literals_and_units() {
    let t = lex("0xFF 1s 50ms 100us 3.14 1e2 \"a\\n\\t\\\"\\\\\"").unwrap();
    assert_eq!(t[0].kind, K::Integer(255));
    assert_eq!(t[1].kind, K::Integer(1_000_000));
    assert_eq!(t[2].kind, K::Integer(50_000));
    assert_eq!(t[3].kind, K::Integer(100));
    assert_eq!(t[6].kind, K::String("a\n\t\"\\".into()));
}
#[test]
fn lexer_rejects_malformed_tokens() {
    for s in [
        "$x",
        "$$",
        "$1$",
        "[oops]",
        "0x",
        "0xGG",
        "42fortnights",
        "18446744073709551616",
        "18446744073709551615s",
        "1e999",
        "1e",
        "1.",
        "1.5ms",
        "\"bad\\q\"",
        "\"oops",
        "\"a\nb\"",
        "&",
        "|",
        "@",
    ] {
        assert!(lex(s).is_err(), "{s}");
    }
}
#[test]
fn parser_precedence_and_associativity() {
    assert_eq!(run("print 20 - 5 - 3\nprint 2 + 3 * 4\nprint (2 + 3) * 4\nprint -2 * 3\nprint !false || false && true").output,["12","14","20","-6","true"]);
}
#[test]
fn parser_reports_pairing_and_argument_errors() {
    for s in [
        "[if] true\nprint 1",
        "[/if]",
        "[loop]\n[/while]",
        "[else]",
        "[out]\n[/out]",
        "[fn] f(\n[/fn]",
        "print (1 + 2",
        "set $x$ : unknown",
        "pin_read",
        "print 1 2",
        "[if] true\n[else]\n[else]\n[/if]",
    ] {
        assert!(parse_source(s).is_err(), "{s}");
    }
}
#[test]
fn nesting_is_bounded() {
    let s = format!("print {}1{}", "(".repeat(200), ")".repeat(200));
    assert!(parse_source(&s)
        .unwrap_err()
        .message
        .contains("nesting limit"));
}
#[test]
fn every_primitive_and_boundary() {
    for (ty, min, max) in [
        ("u8", "0", "255"),
        ("u16", "0", "65535"),
        ("u32", "0", "4294967295"),
        ("u64", "0", "18446744073709551615"),
        ("i8", "-128", "127"),
        ("i16", "-32768", "32767"),
        ("i32", "-2147483648", "2147483647"),
        ("i64", "-9223372036854775808", "9223372036854775807"),
    ] {
        parity(&format!(
            "set $lo$ : {ty} = {min}\nset $hi$ : {ty} = {max}\nprint $lo$\nprint $hi$"
        ));
    }
    parity("set $a$ : f32 = 3.14\nset $b$ : f64 = 2.71828\nset $s$ : str = \"x\"\nset $bval$ : bool = true\nset $p$ : ptr = null\nprint $a$\nprint $b$\nprint $s$\nprint $bval$\nprint $p$ == null");
}
#[test]
fn static_range_failures() {
    for s in [
        "set $x$ : u8 = 256",
        "set $x$ : u16 = 65536",
        "set $x$ : u32 = 4294967296",
        "set $x$ : i8 = -129",
        "set $x$ : i16 = 32768",
        "set $x$ : i32 = -2147483649",
        "set $x$ : i64 = 9223372036854775808",
        "set $x$ : u64 = -1",
        "set $x$ : f32 = 1e39",
    ] {
        rejected(
            s,
            if s.contains("f32") {
                "overflow"
            } else {
                "range"
            },
        );
    }
}
#[test]
fn static_type_failures() {
    for s in [
        "set $x$ : bool = 2",
        "set $x$ : str = 1",
        "set $x$ : u8 = 1.2",
        "set $x$ : void",
        "[if] 1\n[/if]",
        "print true + false",
        "print 1 && true",
        "print !1",
        "print -true",
        "print \"a\" < \"b\"",
        "set $a$ : u64 = 1\nset $b$ : i64 = 2\nprint $a$ + $b$",
        "set $a$ : u8 = 0\nprint $a$ == 256",
    ] {
        assert!(compile(s).is_err(), "{s}");
    }
}
#[test]
fn definite_initialization() {
    rejected("set $x$ : u8\nprint $x$", "uninitialized");
    rejected(
        "set $x$ : u8\n[if] true\n$x$ = 1\n[/if]\nprint $x$",
        "uninitialized",
    );
    parity("set $x$ : u8\n[if] true\n$x$ = 1\n[else]\n$x$ = 2\n[/if]\nprint $x$");
    rejected(
        "set $x$ : u8\n[while] false\n$x$ = 1\n[/while]\nprint $x$",
        "uninitialized",
    );
}
#[test]
fn block_scopes_and_outer_mutation() {
    parity("set $x$ : i32 = 1\n[if] true\n$x$ = 2\nset $local$ : u8 = 7\n[if] true\nset $x$ : str = \"shadow\"\nprint $x$\n[/if]\n[/if]\nprint $x$");
    rejected(
        "[if] true\nset $x$ : u8 = 1\n[/if]\nprint $x$",
        "undeclared",
    );
    rejected("set $x$ : u8\nset $x$ : u8", "duplicate");
}
#[test]
fn loop_break_continue_and_nested_if() {
    let s="set $i$ : u8 = 0\n[while] $i$ < 5\n$i$ = $i$ + 1\n[if] $i$ == 2\ncontinue\n[/if]\n[if] $i$ == 4\nbreak\n[/if]\nprint $i$\n[/while]\n[loop]\n$i$ = $i$ + 1\n[if] $i$ < 7\ncontinue\n[/if]\nbreak\n[/loop]\nprint $i$";
    assert_eq!(run(s).output, ["1", "3", "7"]);
    parity(s);
    rejected("break", "enclosing loop");
    rejected("continue", "enclosing loop");
}
#[test]
fn recursive_and_forward_functions() {
    parity("print fact(6)\ncall greet()\n[fn] fact($n$ : u32) -> u32\n[if] $n$ <= 1\nreturn 1\n[else]\nreturn $n$ * fact($n$ - 1)\n[/if]\n[/fn]\n[fn] greet()\nprint \"hello\"\nreturn\n[/fn]");
}
#[test]
fn function_validation() {
    for (s, part) in [
        ("return 1", "outside"),
        ("[fn] f() -> u8\nprint 1\n[/fn]", "every path"),
        ("[fn] f() -> u8\nreturn\n[/fn]", "missing"),
        ("[fn] f()\nreturn 1\n[/fn]", "convert"),
        ("call missing()", "unknown function"),
        ("[fn] f($x$ : u8)\n[/fn]\ncall f()", "number"),
        ("[fn] f($x$ : void)\n[/fn]", "void"),
        ("[fn] f($x$ : u8, $x$ : u8)\n[/fn]", "duplicate"),
        ("[fn] print()\n[/fn]", "reserved"),
        (
            "[fn] f() -> u8\nreturn $x$\n[/fn]\nset $x$ : u8 = 1",
            "undeclared",
        ),
        ("[if] true\n[fn] f()\n[/fn]\n[/if]", "top level"),
        ("[fn] f()\n[/fn]\n[fn] f()\n[/fn]", "duplicate"),
    ] {
        rejected(s, part);
    }
}
#[test]
fn hardware_state_memory_and_timers() {
    let s="pin_write 4 on\npin_read 4 [out]\nset $x$ : u8\nprint $x$\n[/out]\nset $addr$ : ptr = 0x100\nmem_write $addr$ 4294967295\nmem_read $addr$\n[out]\nset $v$ : u32\nprint $v$\n[/out]\nmemory_write $addr$ 10\nsleep 50ms\nsleep 1s\nsleep 10us";
    let i = run(s);
    assert!(i.hal.pins[&4]);
    assert_eq!(i.hal.memory[&256], 10);
    assert_eq!(i.hal.elapsed_us, 1_050_010);
    parity(s);
}
#[test]
fn capture_reassignment_forms_and_implicit_out() {
    parity("set $x$ : u8\npin_write 4 on\npin_read 4 [out]\n$x$ = _out\nprint _out + 2\n[/out]\nprint $x$\npin_read 5\n[out]\nset $x$ = _out\n[/out]\npin_read 4 [out]\nset $x$ : u8\n[/out]\nprint $x$\n[fn] f() -> u8\nreturn 42\n[/fn]\ncall f() [out]\nset $local$ : u8\nprint $local$\n[/out]");
}
#[test]
fn capture_errors_and_local_lifetime() {
    for (s, part) in [
        (
            "pin_read 4 [out]\nset $x$ : u8\n[/out]\nprint $x$",
            "undeclared",
        ),
        ("print _out", "only available"),
        ("sleep 1ms [out]\nprint _out\n[/out]", "void"),
        ("mem_read 0x100 [out]\nset $v$ : u8\n[/out]", "mismatch"),
        (
            "set $x$ : u16\npin_read 4 [out]\nset $x$ : u8\n[/out]",
            "match existing",
        ),
    ] {
        rejected(s, part);
    }
}
#[test]
fn nested_capture_restores_out() {
    parity("pin_write 4 on\npin_read 4 [out]\npin_read 5 [out]\nprint _out\n[/out]\nprint _out\n[/out]");
}
#[test]
fn runtime_failures_match_c() {
    for s in [
        "set $x$ : u8 = 255\n$x$ = $x$ + 1",
        "set $x$ : i8 = -128\n$x$ = $x$ - 1",
        "set $z$ : u8 = 0\nprint 1 / $z$",
        "set $z$ : u8 = 0\nprint 1 % $z$",
        "set $v$ : u64 = 18446744073709551615\nprint $v$ * $v$",
        "set $a$ : ptr = 1\nmem_read $a$",
        "set $a$ : u8 = 2\npin_write 4 $a$",
        "set $v$ : f64 = 1e308\nprint $v$ * $v$",
    ] {
        let p = compile(s).unwrap();
        assert!(Interpreter::default().run(&p).is_err(), "{s}");
        assert!(!native(s).status.success(), "{s}");
    }
}
#[test]
fn signed_arithmetic_u64_and_strings() {
    parity("set $a$ : i64 = -9223372036854775808\nprint $a$ / -1\nprint -7 % 3\nprint 18446744073709551615 - 1\nprint -18446744073709551615 + 18446744073709551615\nprint \"α\\n\\t\\\"\\\\\"\nprint \"same\" == \"same\"\nprint \"a\" != \"b\"\nprint false == true");
}
#[test]
fn calls_evaluate_left_to_right_and_short_circuit() {
    parity("[fn] mark($x$ : u8) -> u8\nprint $x$\nreturn $x$\n[/fn]\n[fn] both($a$ : u8, $b$ : u8) -> u8\nreturn $a$ + $b$\n[/fn]\n[fn] flag() -> bool\nprint \"unreachable\"\nreturn true\n[/fn]\nprint both(mark(1), mark(2))\nprint false && flag()\nprint true || flag()");
}
#[test]
fn limits_prevent_hangs_and_runaway_recursion() {
    let p = compile("[loop]\ncontinue\n[/loop]").unwrap();
    let mut i = Interpreter::default();
    i.step_limit = 30;
    assert!(i.run(&p).unwrap_err().message.contains("step limit"));
    let s = "[fn] f($n$ : u8) -> u8\n[if] $n$ == 0\nreturn 0\n[else]\nreturn f($n$)\n[/if]\n[/fn]\nprint f(1)";
    let p = compile(s).unwrap();
    assert!(Interpreter::default()
        .run(&p)
        .unwrap_err()
        .message
        .contains("nesting limit"));
    assert!(!native(s).status.success());
}
#[test]
fn hal_unwritten_values_alignment_capacity_timer() {
    let span = ordo::token::Span {
        line: 1,
        column: 1,
        ..Default::default()
    };
    let mut h = SimHal::default();
    assert_eq!(h.pin_read(7, span).unwrap(), 0);
    assert_eq!(h.mem_read(4, span).unwrap(), 0);
    assert!(h.mem_read(3, span).is_err());
    for n in 0..1024 {
        h.mem_write(n * 4, n as u32, span).unwrap();
    }
    assert!(h.mem_write(8192, 1, span).is_err());
    h.mem_write(0, 99, span).unwrap();
    h.sleep(u64::MAX, span).unwrap();
    assert!(h.sleep(1, span).is_err());
}
#[test]
fn value_coercions_and_boundaries() {
    let s = ordo::token::Span::default();
    assert_eq!(
        Value::Bool(true).coerce(Type::U8, s).unwrap(),
        Value::Int(1)
    );
    assert_eq!(Value::Null.coerce(Type::Ptr, s).unwrap(), Value::Int(0));
    assert!(Value::Int(2).coerce(Type::Bool, s).is_err());
    assert!(Value::Float(f64::MAX).coerce(Type::F32, s).is_err());
}
#[test]
fn telemetry_end_to_end() {
    let source = include_str!("../examples/telemetry_node.od");
    let i = run(source);
    assert_eq!(i.hal.memory[&0x3FF44004], 43);
    assert_eq!(i.hal.elapsed_us, 150_100);
    parity(source);
}
#[test]
fn cli_modes_and_exit_statuses() {
    let binary = env!("CARGO_BIN_EXE_ordo");
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/telemetry_node.od");
    for mode in ["run", "check", "ast", "emit-c"] {
        let o = Command::new(binary)
            .args([mode, file])
            .env("ORDO_VIRTUAL_TIME", "1")
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(!o.stdout.is_empty());
        if mode == "check" {
            assert!(o.stderr.is_empty());
        }
    }
    for args in [
        vec![],
        vec!["oops", file],
        vec!["run", "missing.od"],
        vec!["run", "README.md"],
    ] {
        assert!(!Command::new(binary)
            .args(args)
            .output()
            .unwrap()
            .status
            .success());
    }
    let d = Temp::new();
    let bad = d.0.join("bad.od");
    fs::write(&bad, "set $x$ : u8 = 999").unwrap();
    let o = Command::new(binary)
        .arg("check")
        .arg(&bad)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("bad.od:1:"));
}

#[test]
fn constant_short_circuit_does_not_evaluate_dead_arithmetic() {
    parity("print false && (1 / 0 == 0)\nprint true || (1 % 0 == 1)");
    rejected("print false && missing()", "unknown function");
}
#[test]
fn generated_c_empty_unused_and_nul_strings() {
    parity("");
    parity("set $unused$ : u8\n[fn] unused()\nset $x$ : str = \"hello\"\n[/fn]\nprint \"a\0b\"");
}

#[test]
fn long_left_associative_chains_fail_without_stack_overflow() {
    let s = format!("print {}", vec!["1"; 10_000].join(" + "));
    assert!(parse_source(&s)
        .unwrap_err()
        .message
        .contains("nesting limit"));
}
#[test]
fn returns_inside_captures_and_nested_loop_unwinding() {
    parity("[fn] f() -> u8\npin_read 4 [out]\nreturn _out\n[/out]\n[/fn]\nprint f()\nset $i$ : u8 = 0\n[while] $i$ < 3\n$i$ = $i$ + 1\npin_read 4 [out]\n[if] $i$ == 1\ncontinue\n[/if]\n[loop]\n[if] true\nbreak\n[/if]\n[/loop]\n[if] $i$ == 3\nbreak\n[/if]\nprint $i$\n[/out]\n[/while]");
}
#[test]
fn fuzz_ascii_frontend_does_not_panic() {
    let mut seed = 17u32;
    let alphabet = b"set $x$:u8=42\n[if]/()+-*%&|!\"\\ abc01,\t";
    for _ in 0..1000 {
        let mut source = String::new();
        for _ in 0..64 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            source.push(alphabet[seed as usize % alphabet.len()] as char);
        }
        let _ = compile(&source);
    }
}
#[test]
fn output_writer_errors_are_diagnostics() {
    struct Broken;
    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "closed",
            ))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut i = Interpreter::default();
    i.set_output_writer(Broken);
    assert!(i
        .run(&compile("print 1").unwrap())
        .unwrap_err()
        .message
        .contains("output failed"));
}

#[test]
fn external_hal_and_embedded_entrypoint_link_and_execute() {
    let dir = Temp::new();
    let c = dir.0.join("program.c");
    let binary = dir.0.join("embedded");
    let p=compile("pin_write 4 on\npin_read 4 [out]\nprint _out\n[/out]\nmem_write 0x100 42\nmem_read 0x100 [out]\nprint _out\n[/out]\nsleep 1ms").unwrap();
    fs::write(&c, ordo::codegen_c::emit(&p).unwrap()).unwrap();
    let result = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic-errors",
            "-DORDO_EXTERNAL_HAL",
            "-DORDO_NO_MAIN",
        ])
        .arg(&c)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/external_hal.c"
        ))
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = Command::new(binary).output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"1\n42\n");
    assert!(output.stderr.is_empty());
}
#[test]
fn simulated_infinite_loops_are_bounded_in_both_backends() {
    let source = "[loop]\ncontinue\n[/loop]";
    let mut i = Interpreter::default();
    i.step_limit = 100;
    assert!(i
        .run(&compile(source).unwrap())
        .unwrap_err()
        .message
        .contains("step limit"));
    let result = native(source);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("step limit"));
}

#[test]
fn functions_read_and_mutate_global_scope_without_caller_local_capture() {
    parity("set $total$ : u32 = 1\n[fn] add($n$ : u32) -> u32\n$total$ = $total$ + $n$\nreturn $total$\n[/fn]\n[fn] caller($total$ : u32) -> u32\nprint add($total$)\nreturn $total$\n[/fn]\nprint caller(4)\nprint $total$\n[if] true\nset $total$ : u32 = 100\nprint add(2)\nprint $total$\n[/if]\nprint $total$");
}

#[test]
fn editor_example_compiles_and_runs_with_the_toolchain() {
    parity(include_str!("../../vscode-extension/examples/example.od"));
}

#[test]
fn safe_numeric_widening_and_integer_gpio_states() {
    parity("set $small$ : u8 = 7\nset $large$ : u32 = $small$\nprint $small$ * $large$\nset $signed$ : i16 = $small$\nprint $signed$ + $small$\nset $single$ : f32 = 3.14\nset $double$ : f64 = $single$\nprint $single$ + $double$\nset $state$ : i32 = 1\npin_write 4 $state$\npin_read 4 [out]\nset $captured$ : u32\nprint $captured$\n[/out]");
    rejected("set $a$ : u32 = 1\nset $b$ : u8 = $a$", "mismatch");
}
