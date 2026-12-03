// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Moved from `tcl-compiler/src/ir/source_bpf_command.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceBpfModuleBinding;
use tcl_compiler::command_binding::ir::*;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::SourceSegmentationPurpose;
use tcl_lexer::Span;
use tcl_lexer::TokenType;
use tcl_registry::CommandRegistry;
use tcl_registry::bpf_op::BpfOpKind;
use tcl_registry::bpf_op::BpfScalarWidth;
use tcl_registry::bpf_op::BpfVerdictKind;
use tcl_source::words::WordExpr;

fn closed_phase_fixture(
    registry: &CommandRegistry,
) -> (Module, tcl_compiler::command_binding::ir::Script) {
    let config = LexerConfig::for_profile(registry.profile());
    let module = tcl_compiler::lowering::lower_to_ir_with_dialect(
        "accept",
        registry.facts(),
        config,
        registry.profile(),
    );
    let args = Vec::new();
    let tokens = CommandTokens::generated_bpf_operation(
        BpfOpKind::Verdict(BpfVerdictKind::Accept),
        &args,
        Span::empty(0),
        registry.facts(),
    )
    .unwrap();
    let script =
        tcl_compiler::command_binding::ir::Script::from_statements(vec![Statement::Call {
            span: Span::empty(0),
            command: "accept".to_owned(),
            canonical_command: None,
            args,
            defs: Vec::new(),
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: Some(tokens),
            foreach_groups: None,
        }]);
    (module, script)
}

#[test]
fn closed_bpf_effects_keep_script_module_registry_and_config_current() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let (module, script) = closed_phase_fixture(registry);
    let config = module.native_lexer_config();
    let context = module.source_bpf_module_context(registry.facts()).unwrap();
    let effects = context
        .closed_effects_for(&module, registry.facts(), &script, config)
        .unwrap();
    let build = |script, module, registry, config| {
        tcl_compiler::cfg_builder::build_cfg_function_in_bpf_selected_scope(
            "generated-label",
            script,
            module,
            registry,
            config,
            &effects,
        )
    };
    assert!(build(&script, &module, registry.facts(), config).is_some());
    let mut changed = script.clone();
    changed.statements.push(script.statements[0].clone());
    assert!(build(&changed, &module, registry.facts(), config).is_none());
    let (foreign, _) = closed_phase_fixture(registry);
    assert!(build(&script, &foreign, registry.facts(), config).is_none());
    let foreign_registry = CommandRegistry::build_default();
    assert!(build(&script, &module, foreign_registry.facts(), config).is_none());
    let mut changed_config = config;
    changed_config.strict_quoting = !changed_config.strict_quoting;
    assert!(build(&script, &module, registry.facts(), changed_config).is_none());
}

#[test]
fn closed_bpf_effects_refuse_missing_selection_and_effectful_conditions() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let (module, script) = closed_phase_fixture(registry);
    let config = module.native_lexer_config();
    let context = module.source_bpf_module_context(registry.facts()).unwrap();
    assert!(
        context
            .closed_effects_for(&module, registry.facts(), &script, config)
            .is_some()
    );
    let mut unselected = script.clone();
    unselected.statements[0]
        .tokens_mut()
        .unwrap()
        .source_bpf_command = None;
    assert!(
        context
            .closed_effects_for(&module, registry.facts(), &unselected, config)
            .is_none()
    );
    let conditional =
        tcl_compiler::command_binding::ir::Script::from_statements(vec![Statement::If {
            span: Span::empty(0),
            clauses: vec![tcl_compiler::command_binding::ir::IfClause {
                condition: tcl_compiler::parse_expr("[unknown]", None),
                condition_span: Span::empty(0),
                condition_base: None,
                body: script,
                body_span: Span::empty(0),
            }],
            else_body: None,
            else_span: None,
        }]);
    assert!(
        context
            .closed_effects_for(&module, registry.facts(), &conditional, config)
            .is_none()
    );
}

struct Fixture {
    tokens: CommandTokens,
    args: Vec<String>,
    image: SourceImage,
    config: LexerConfig,
    region: Span,
}

fn fixture(source: &str, registry: &CommandRegistry) -> Fixture {
    let module = tcl_compiler::lowering::lower_to_ir_with_dialect(
        source,
        registry.facts(),
        LexerConfig::for_profile(registry.profile()),
        registry.profile(),
    );
    let Statement::Call {
        tokens: Some(tokens),
        args,
        ..
    } = &module.top_level.statements[0]
    else {
        panic!("actual source command");
    };
    Fixture {
        tokens: tokens.clone(),
        args: args.clone(),
        image: module.source.clone(),
        config: module.native_lexer_config(),
        region: Span::new(0, u32::try_from(source.len()).unwrap()),
    }
}

fn install(fixture: &mut Fixture, registry: &CommandRegistry) -> bool {
    fixture.tokens.install_source_bpf_command(
        fixture.image.clone(),
        fixture.region,
        fixture.config,
        SourceSegmentationPurpose::WholeInput,
        &fixture.args,
        registry.facts(),
    )
}

#[test]
fn original_bpf_module_context_refuses_replaced_source_configuration_or_registry() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let module = tcl_compiler::lowering::lower_to_ir_with_dialect(
        "drop",
        registry.facts(),
        LexerConfig::for_profile(registry.profile()),
        registry.profile(),
    );
    let context = module.source_bpf_module_context(registry.facts()).unwrap();
    assert!(context.matches_module(&module, registry.facts()));
    for mutate in [
        (|module: &mut Module| module.source = SourceImage::document("pass")) as fn(&mut Module),
        |module| module.source = SourceImage::native(module.source.bytes()),
        |module| module.lexer_config.strict_quoting = !module.lexer_config.strict_quoting,
        |module| module.registry_snapshot = None,
        |module| module.facts.retained_source_bindings = None,
    ] {
        let mut changed = module.clone();
        mutate(&mut changed);
        assert!(!context.matches_module(&changed, registry.facts()));
        assert!(
            changed
                .source_bpf_module_context(registry.facts())
                .is_none()
        );
    }
    assert!(!context.matches_module(&module, CommandRegistry::build_default().facts()));
}

#[test]
fn original_bpf_selection_retains_actual_source_and_refuses_changed_vectors_or_registry() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let mut original = fixture("::drop", registry);
    assert!(install(&mut original, registry));
    let receipt = original.tokens.source_bpf_command.clone().unwrap();
    assert!(matches!(
        receipt
            .descriptor(&original.tokens, &original.args, registry.facts())
            .unwrap()
            .unwrap()
            .bpf_op
            .unwrap()
            .kind,
        BpfOpKind::Verdict(BpfVerdictKind::Drop)
    ));
    assert_eq!(
        receipt
            .original_words(&original.tokens, &original.args, registry.facts())
            .unwrap()[0]
            .image(),
        &original.image
    );
    let mut changed = original.tokens.clone();
    let WordExpr::Literal { text, .. } = &mut changed.word_exprs[0] else {
        panic!("actual literal head");
    };
    *text = "pass".into();
    changed.argv_texts[0] = "pass".into();
    assert!(
        receipt
            .descriptor(&changed, &original.args, registry.facts())
            .is_none()
    );
    assert!(
        receipt
            .descriptor(
                &original.tokens,
                &original.args,
                CommandRegistry::build_default().facts()
            )
            .is_none()
    );
    assert!(!changed.install_source_bpf_command(
        original.image.clone(),
        original.region,
        original.config,
        SourceSegmentationPurpose::WholeInput,
        &original.args,
        registry.facts()
    ));

    let mut unknown = fixture("custom_field destination", registry);
    assert!(install(&mut unknown, registry));
    assert!(
        unknown
            .tokens
            .source_bpf_command
            .as_ref()
            .unwrap()
            .descriptor(&unknown.tokens, &unknown.args, registry.facts())
            .unwrap()
            .is_none()
    );
    let mut forged = fixture("pass", registry);
    forged.tokens.word_exprs[0] =
        WordExpr::from_lossy_snapshot("pass", Span::new(0, 4), TokenType::Esc, true, false);
    assert!(!install(&mut forged, registry));
}

#[test]
fn generated_bpf_operation_owns_its_typed_selection_and_data_without_original_words() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("bpf").commands();
    let operation = BpfOpKind::ScalarSet(BpfScalarWidth::I64);
    let args = vec!["with space\0$literal".into(), "3".into()];
    let mut tokens = CommandTokens::generated_bpf_operation(
        operation,
        &args,
        Span::new(8, 12),
        registry.facts(),
    )
    .unwrap();
    let receipt = tokens.source_bpf_command.clone().unwrap();
    assert_eq!(
        receipt
            .descriptor(&tokens, &args, registry.facts())
            .unwrap()
            .unwrap()
            .bpf_op
            .unwrap()
            .kind,
        operation
    );
    assert!(
        receipt
            .original_words(&tokens, &args, registry.facts())
            .is_none()
    );
    let mut changed_args = args.clone();
    changed_args[1] = "4".into();
    assert!(
        receipt
            .descriptor(&tokens, &changed_args, registry.facts())
            .is_none()
    );
    tokens.argv_texts[1] = "different".into();
    assert!(
        receipt
            .descriptor(&tokens, &args, registry.facts())
            .is_none()
    );
}
