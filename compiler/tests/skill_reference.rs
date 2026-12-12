//! Keep the AI reference executable: snippets, canonical files, and expected state.
use ordo::{compile, interpreter::Interpreter};
const SKILL: &str = include_str!("../../docs/ORDO_SKILL.md");
fn snippets() -> Vec<String> {
    SKILL
        .split("```ordo\n")
        .skip(1)
        .map(|part| {
            let (code, _) = part.split_once("\n```").expect("closed Ordo fence");
            format!("{code}\n")
        })
        .collect()
}
#[test]
fn every_positive_skill_fence_checks_and_runs() {
    let snippets = snippets();
    assert_eq!(snippets.len(), 4);
    let expected: &[&[&str]] = &[
        &["true", "7", "7"],
        &["1", "1", "1", "blink complete"],
        &["1250", "1260", "1270", "1270"],
        &[
            "60",
            "ok",
            "90",
            "alert",
            "120",
            "alert",
            "error: input out of range",
            "0",
        ],
    ];
    for (source, output) in snippets.iter().zip(expected) {
        let p = compile(source).unwrap();
        let mut i = Interpreter::default();
        i.run(&p).unwrap();
        assert_eq!(&i.output, output);
    }
}
#[test]
fn three_published_examples_are_exact_copies_and_have_expected_hal_state() {
    let snippets = snippets();
    let files = [
        include_str!("../examples/skill/01_gpio_blink.od"),
        include_str!("../examples/skill/02_sensor_polling.od"),
        include_str!("../examples/skill/03_modular_telemetry.od"),
    ];
    let timers = [300_000, 300, 3000];
    for (index, file) in files.iter().enumerate() {
        assert_eq!(snippets[index + 1], *file);
        let mut i = Interpreter::default();
        i.run(&compile(file).unwrap()).unwrap();
        assert_eq!(i.hal.elapsed_us, timers[index]);
        match index {
            0 => assert!(!i.hal.pins[&4]),
            1 => {
                assert_eq!(i.hal.memory[&0x1000], 1280);
                assert_eq!(i.hal.memory[&0x1004], 1);
            }
            2 => assert_eq!(i.hal.memory[&0x2000], 60),
            _ => unreachable!(),
        }
    }
}
#[test]
fn reference_antipatterns_really_are_rejected() {
    for source in [
        "set speed : u8 = 42",
        "if true: print 1",
        "set $x$ : int = 1",
        "[if] true\nprint 1",
        "set $x$ : u8\nprint $x$",
        "set $x$ : u32 = 1\nset $y$ : u8 = $x$",
        "set $x$ : u8 = 1\n[if] $x$\n[/if]",
        "set $x$ : u8 = pin_read(4)",
        "pin_read 4 [out]\nset $v$ : u8\n[/out]\nprint $v$",
        "[fn] report()\n[/fn]\nreport()",
        "pin_write(4, on)",
        "print 1 as u8",
        "[loop] 3\nbreak\n[/loop]",
        "print 1.5ms",
    ] {
        assert!(compile(source).is_err(), "unexpectedly accepted: {source}");
    }
}
#[test]
fn documented_conversion_exceptions_match_the_checker() {
    for source in [
        "set $a$ : u8 = 1\nset $b$ : u32 = $a$",
        "set $b$ : bool = 1",
        "set $a$ : u8 = on",
        "set $a$ : u8 = null",
        "set $a$ : f32 = 3.14",
        "print false && (1 / 0 == 0)",
    ] {
        assert!(compile(source).is_ok(), "{source}");
    }
    for source in [
        "set $a$ : u8 = 1\nset $b$ : f32 = $a$",
        "set $a$ : f64 = 3.14\nset $b$ : f32 = $a$",
        "set $a$ : u8 = 1\nprint $a$ + 256",
        "set $a$ : bool = 2",
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
}
