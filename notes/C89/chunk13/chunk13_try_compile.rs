use std::hint::black_box;
use std::time::Instant;
use tcl_bytecode::Op;
use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_runtime_api::{CompileService, ProcedureCompileTarget, ProcedureDispatch};

fn main() {
    let mode = std::env::args().nth(1).expect("ordinary or inline");
    let word = std::env::args().nth(2).unwrap_or_else(|| "tcl9.0".into());
    let profile = tcl_registry::model::resolve_environment(&word).unit_profile();
    let service = BytecodeCompileService::for_profile(profile);
    let command = match mode.as_str() {
        "ordinary" => {
            "try {error $arg} on error {msg opts} {set saved $msg} trap {EXAMPLE} {other meta} {set saved $other} finally {set clean 1}\n"
        }
        "inline" => "set status [catch {try {error $arg} on error {msg opts} {set saved $msg}}]\n",
        _ => panic!("unknown case"),
    };
    let body = command.repeat(30);
    let params = ["arg".to_owned()];
    let compile = || {
        service
            .compile_procedure_for_profile(
                ProcedureCompileTarget {
                    source: black_box(&body),
                    parameters: &params,
                    namespace: "",
                },
                profile,
                ProcedureDispatch::Optimised,
            )
            .unwrap()
    };
    let probe = compile();
    let instructions = &probe.top_level.instructions;
    let guarded = instructions
        .iter()
        .filter(|i| i.release_compiled.is_some())
        .count();
    let catch = instructions
        .iter()
        .filter(|i| i.op == Op::BEGIN_CATCH4)
        .count();
    match mode.as_str() {
        "ordinary" => assert_eq!(guarded, 30),
        "inline" => assert!(catch >= 60),
        _ => unreachable!(),
    }
    let _ = black_box(compile());
    let start = Instant::now();
    for _ in 0..15 {
        black_box(compile());
    }
    println!(
        "{word} {mode} commands=30 compiles=15 guarded={guarded} beginCatch={catch} wall_ms={:.3}",
        start.elapsed().as_secs_f64() * 1000.0
    );
}
