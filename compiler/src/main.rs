use ordo::{hal::SimHal, interpreter::Interpreter};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
fn execute() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h") {
        println!("Ordo {}\nUsage: ordo <run|check|ast|emit-c> <file.od>\nSet ORDO_VIRTUAL_TIME=1 to simulate sleeps without waiting.",env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.len() != 2 || !matches!(args[0].as_str(), "run" | "check" | "ast" | "emit-c") {
        return Err("Usage: ordo <run|check|ast|emit-c> <file.od>".into());
    }
    let path = &args[1];
    if Path::new(path).extension().and_then(|s| s.to_str()) != Some("od") {
        return Err("source file must have the .od extension".into());
    }
    let source = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let p = ordo::parse_source(&source).map_err(|e| format!("{path}:{e}"))?;
    if args[0] == "ast" {
        println!("{p:#?}");
        return Ok(());
    }
    ordo::typeck::check(&p).map_err(|e| format!("{path}:{e}"))?;
    match args[0].as_str() {
        "check" => println!("{path}: OK"),
        "emit-c" => {
            let c = ordo::codegen_c::emit(&p).map_err(|e| format!("{path}:{e}"))?;
            io::stdout()
                .lock()
                .write_all(c.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        "run" => {
            let hal = SimHal {
                real_time: env::var("ORDO_VIRTUAL_TIME").as_deref() != Ok("1"),
                log_writer: Some(Box::new(io::stderr())),
                ..Default::default()
            };
            let mut interpreter = Interpreter::new(hal);
            interpreter.set_output_writer(io::stdout());
            interpreter.run(&p).map_err(|e| format!("{path}:{e}"))?;
        }
        _ => unreachable!(),
    }
    Ok(())
}
fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
