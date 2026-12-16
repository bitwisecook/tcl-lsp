#[test]
fn string_repeat_c55_budget_replay() {
    use tcl_dialect::TclVersion;

    for release in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let repeat = |count: &str| {
            let mut vm = Vm::new();
            vm.set_runtime_version(release);
            vm.set_value_size_limit(Some(6));
            let mut asm = Asm::new();
            asm.push("ab").push(count).op(Op::STR_REPEAT, &[]);
            let top_level = asm.build();
            vm.run_module(&tcl_bytecode::ModuleAsm {
                profile: vm.dialect_profile(),
                source: String::new(),
                source_namespace: String::new(),
                plain_command_dispatch: false,
                top_level_body: top_level.clone(),
                top_level,
                procedures: HashMap::new(),
                procedure_provenance: HashMap::new(),
                manifest: None,
            })
        };
        assert_eq!(ok_str(&repeat("3")), "ababab", "{release:?}");
        assert_eq!(err_str(&repeat("4")), "value size limit exceeded", "{release:?}");
    }
}
