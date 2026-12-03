#[test]
fn original_native_source_cards_require_complete_original_header_grammar() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let config =
        tcl_lexer::LexerConfig::for_file_grammar(context.commands().profile().unwrap().grammar);
    let missing = tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(context.commands().facts(), config),
        "proc f {} {return VALUE}",
    );
    assert!(
        missing
            .facts
            .original_native_declaration_body_units
            .is_empty()
    );
}
