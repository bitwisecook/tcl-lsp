#[test]
fn possible_root_script_sink_uses_original_argv_without_execution_grant() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        "set x [read $fd]\neval $x",
        registry,
        false,
    );
    let warnings =
        tcl_compiler::taint::find_taint_warnings_for_cu(&unit, registry, registry.profile());
    assert!(
        warnings
            .iter()
            .any(|warning| warning.code.to_string() == "T100"
                && warning.sink_command == "eval"
                && warning.variable == "x")
    );
    assert!(unit.ir_module.source_entry.native_entry.is_none());
    assert!(unit.ir_module.source_metadata_input.is_none());
}
