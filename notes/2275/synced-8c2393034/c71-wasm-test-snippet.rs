
#[test]
fn chunk10_c71_relative_alias_runs_in_the_matched_wasm_runtime() {
    let runtime = real_link_runtime().expect("matched wasm runtime is required");
    let fixture = std::env::var_os("CHUNK10_C71_FIXTURE").expect("C71 fixture");
    let oracle = std::env::var_os("CHUNK10_C71_ORACLE").expect("pinned Tcl 9.0.5");
    let script = std::fs::read_to_string(&fixture).expect("read C71 fixture");
    let native = Command::new(oracle).arg(&fixture).output().expect("run C Tcl");
    assert!(native.status.success(), "{native:?}");
    assert!(native.stderr.is_empty(), "{native:?}");
    let native_stdout = String::from_utf8(native.stdout).expect("C Tcl stdout");
    let actual = run_real_link(&runtime, "chunk10_c71", &script, "list chunk10-c71");
    let wasm_stdout = actual.strip_suffix("chunk10-c71").expect("WASM query completed");
    println!("Runtime {}", runtime.display());
    println!("C Tcl stdout:\n{native_stdout}");
    println!("WASM stdout:\n{wasm_stdout}");
    assert_eq!(native_stdout.lines().next(), Some("relative 1 0"));
    assert_eq!(wasm_stdout.lines().next(), native_stdout.lines().next());
}
