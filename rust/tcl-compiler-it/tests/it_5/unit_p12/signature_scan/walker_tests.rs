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

//! Moved from `tcl-compiler/src/signature_scan/walker.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::arg_role::ArgRole;
use tcl_registry::hooks::AnalyserHookId;

#[test]
fn original_signature_root_and_bodies_keep_file_bom_and_parent_word_geometry() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Readonly signature/header geometry, not successful creation or body execution.
    let mut prepared = tcl_compiler::analyser::Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    let context = input.context_registry();
    let registry = context.commands();
    let source =
        "\u{feff}proc real {} {}\nif 1 {\u{feff}proc hidden {} {}}\nif 1 {proc shown {} {}}";
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let mut config = input.lexer_config();
        config.leading_bom = bom;
        config.braced_var = tcl_lexer::BracedVarStyle::FirstClose;
        let result = tcl_compiler::signature_scan::extract_signatures_with_config(
            source,
            config,
            registry.facts(),
        );
        assert_eq!(
            result.procs.contains_key("::real"),
            bom == tcl_lexer::LeadingBom::Skip
        );
        assert!(!result.procs.contains_key("::hidden"));
        let shown = result.procs.get("::shown").unwrap();
        assert_eq!(source.get(shown.name_range.as_range()), Some("shown"));
        let original = result
            .command_invocations
            .iter()
            .find(|call| call.name == "\u{feff}proc" && call.range.start() > 3)
            .unwrap();
        assert_eq!(source.get(original.range.as_range()), Some("\u{feff}proc"));
        let key = original
            .original_name_input
            .as_ref()
            .unwrap()
            .original_word_key()
            .unwrap();
        assert_eq!(
            key.source_image(),
            &tcl_lexer::SourceImage::document(source)
        );
        assert_eq!(key.lexer_config(), config);
        assert_eq!(key.bytes(), "\u{feff}proc".as_bytes());
    }
}

#[test]
fn selected_scan_clauses_use_availability_and_original_keyword_values() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source/API contract: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    // These are readonly signature projections, not executed Tcl results.
    for (environment, count) in [("tcl8.4", 0), ("tcl8.6", 2)] {
        let registry = tcl_registry::model::ingress::static_context_for(environment).commands();
        let result = tcl_compiler::signature_scan::extract_signatures(
            "try {proc guarded {} {}} finally {proc cleanup {} {}}",
            registry.facts(),
        );
        assert_eq!(result.procs.len(), count, "{environment}");
    }
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let escaped = tcl_compiler::signature_scan::extract_signatures(
        "if 1 th\\en {proc selected {} {}}",
        registry.facts(),
    );
    assert!(escaped.procs.contains_key("::selected"));
    let computed = tcl_compiler::signature_scan::extract_signatures(
        "if 1 $keyword {proc withheld {} {}}",
        registry.facts(),
    );
    assert!(computed.procs.is_empty());
}

#[test]
fn selected_scan_variable_elements_use_member_effect_and_written_offsets() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    const SUBCOMMANDS: &[tcl_registry::SubCommand] = &[tcl_registry::SubCommand {
        name: "grow",
        arity: tcl_registry::Arity::exact(2),
        arg_roles: &[(0, ArgRole::VarWrite)],
        var_elements_effect: Some(tcl_registry::VarElementsEffect::AppendsListElements {
            values_from: 1,
        }),
        ..tcl_registry::SubCommand::DEFAULT
    }];
    crate::install_surfaces();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "search-path",
        subcommands: SUBCOMMANDS,
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let result = tcl_compiler::signature_scan::extract_signatures(
        "search-path grow auto_path /opt/library",
        registry.facts(),
    );
    assert_eq!(result.auto_path_entries.len(), 1);
    assert_eq!(result.auto_path_entries[0].raw, "/opt/library");
    let selected = tcl_source::segment::segment_commands("search-path grow auto_path /opt/library");
    assert_eq!(result.auto_path_entries[0].range, selected[0].argv[3].span);
    assert_eq!(
        tcl_compiler::signature_scan::extract_signatures(
            "search-path grow unrelated /opt/library",
            registry.facts(),
        )
        .auto_path_entries,
        [] as [tcl_compiler::signature_scan::types::SignatureAutoPathEntry; 0]
    );
}

fn selected_inventory(
    source: &str,
    registry: &tcl_registry::CommandRegistry,
    metadata: tcl_compiler::registry_invocation::InvocationMetadataInput<'_>,
) -> (
    tcl_lexer::LexerConfig,
    tcl_compiler::command_binding::SourceCommandBindings,
) {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            metadata_context: metadata,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (config, bindings)
}

#[test]
fn selected_scan_inventory_keeps_replacements_and_direct_renamed_operands() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source/API contract: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, expected) in [
        ("rename catch guard; guard {proc selected {} {}}", true),
        ("proc catch args {}; catch {proc selected {} {}}", false),
        ("rename catch {}; catch {proc selected {} {}}", false),
    ] {
        let (config, bindings) = selected_inventory(
            source,
            registry,
            tcl_compiler::registry_invocation::InvocationMetadataInput::default(),
        );
        let selected = tcl_compiler::signature_scan::extract_signatures_with_original_bindings(
            source,
            config,
            registry.facts(),
            &bindings,
        );
        assert_eq!(
            selected.procs.contains_key("::selected"),
            expected,
            "{source}"
        );
    }
    // Compatibility describes the supplied header, without claiming its
    // current installer. Only an actual inventory can exclude replacement.
    let header = tcl_compiler::signature_scan::extract_signatures(
        "proc catch args {}; catch {proc header_only {} {}}",
        registry.facts(),
    );
    assert!(header.procs.contains_key("::header_only"));
}

#[test]
fn selected_scan_supplied_availability_and_missing_owner_are_terminal() {
    crate::install_surfaces();
    // Source/API contract: naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let source = "try {proc selected {} {}} finally {}";
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(std::sync::Arc::clone(registry)),
    );
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, older, config);
    for metadata in [
        tcl_compiler::registry_invocation::InvocationMetadataInput::SuppliedSource(Some(&input)),
        tcl_compiler::registry_invocation::InvocationMetadataInput::SuppliedSource(None),
    ] {
        let (config, bindings) = selected_inventory(source, registry, metadata);
        let result = tcl_compiler::signature_scan::extract_signatures_with_original_bindings(
            source,
            config,
            registry.facts(),
            &bindings,
        );
        assert!(result.procs.is_empty());
    }
    assert!(
        tcl_compiler::signature_scan::extract_signatures(source, registry.facts())
            .procs
            .contains_key("::selected")
    );
}

#[test]
fn selected_scan_captured_prefixes_cannot_borrow_written_body_tokens() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source/API contract: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "interp alias {} branch {} if 1; branch {proc withheld {} {}}";
    let (config, bindings) = selected_inventory(
        source,
        registry,
        tcl_compiler::registry_invocation::InvocationMetadataInput::default(),
    );
    let result = tcl_compiler::signature_scan::extract_signatures_with_original_bindings(
        source,
        config,
        registry.facts(),
        &bindings,
    );
    assert!(!result.procs.contains_key("::withheld"));
    assert!(
        result
            .command_invocations
            .iter()
            .any(|invocation| invocation.name == "branch")
    );
    let expanded = tcl_compiler::signature_scan::extract_signatures(
        "catch {*}{proc withheld {} {}}",
        registry.facts(),
    );
    assert!(expanded.procs.is_empty());
}

#[test]
fn multiple_handlers_dispatch_correctly() {
    crate::install_surfaces();
    // The document's own tcl8.6 grammar, as `extract_signatures` derives it.
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "package require Tcl 8.6\nsource /abs/path.tcl\nproc bar {} {}",
        registry.facts(),
    );
    assert_eq!(result.package_requires.len(), 1);
    assert_eq!(result.package_requires[0].name, "Tcl");
    assert_eq!(result.source_targets.len(), 1);
    assert_eq!(result.source_targets[0].raw_path, "/abs/path.tcl");
    assert!(result.procs.contains_key("::bar"));
    assert_eq!(result.command_invocations.len(), 3);
}

#[test]
fn custom_registry_hook_dispatches_without_a_command_spelling_branch() {
    crate::install_surfaces();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "background-load-script",
        arity: tcl_registry::Arity::exact(1),
        analyser_hook: Some(AnalyserHookId::Source),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let result = tcl_compiler::signature_scan::extract_signatures(
        "background-load-script /opt/app/init.tcl",
        registry.facts(),
    );

    assert_eq!(result.source_targets.len(), 1);
    assert_eq!(result.source_targets[0].raw_path, "/opt/app/init.tcl");
}

#[test]
fn qualified_heads_and_registry_subcommand_prefixes_keep_signature_facts() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "::package req Tcl 8.6\n::namespace ev tools {::proc helper {} {}}",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );

    assert_eq!(result.package_requires.len(), 1);
    assert!(result.procs.contains_key("::tools::helper"));
}

#[test]
fn namespace_eval_recurses_into_body() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace eval ns { proc inner {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::ns::inner"));
}

#[test]
fn namespace_eval_absolute_rebases_prefix() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace eval outer { namespace eval ::abs { proc foo {} {} } }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    // The inner ::abs eval should rebase, not nest under outer.
    assert!(result.procs.contains_key("::abs::foo"));
}

#[test]
fn handle_if_then_else_recurses_both_branches() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "if {$x} { proc thenproc {} {} } else { proc elseproc {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::thenproc"));
    assert!(result.procs.contains_key("::elseproc"));
}

#[test]
fn handle_if_elseif_chain_recurses_each_body() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "if {$x} { proc a {} {} } elseif {$y} { proc b {} {} } elseif {$z} { proc c {} {} } else { proc d {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    for name in ["::a", "::b", "::c", "::d"] {
        assert!(result.procs.contains_key(name), "missing {name}");
    }
}

#[test]
fn handle_if_explicit_then_keyword() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "if {$x} then { proc thenproc {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::thenproc"));
}

#[test]
fn handle_catch_braced_body() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "catch { proc inner {} {} } result",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::inner"));
}

#[test]
fn handle_catch_unbraced_body_skipped() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "catch $script",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    // No procs since the body cannot be statically analysed.
    assert!(result.procs.is_empty());
}

#[test]
fn handle_try_with_finally() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "try { proc tryproc {} {} } finally { proc finallyproc {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::tryproc"));
    assert!(result.procs.contains_key("::finallyproc"));
}

#[test]
fn handle_try_with_on_handler() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "try { proc tryproc {} {} } on error {res opts} { proc onproc {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::tryproc"));
    assert!(result.procs.contains_key("::onproc"));
}

#[test]
fn handle_try_with_trap_handler() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "try { proc tryproc {} {} } trap {ARITH DIVZERO} {res opts} { proc trapproc {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::tryproc"));
    assert!(result.procs.contains_key("::trapproc"));
}

#[test]
fn class_definer_families_recognised_from_registry() {
    crate::install_surfaces();
    // TP guard: every class definer emits a class record via registry
    // dispatch.
    for (src, key) in [
        ("oo::class create A {}", "::A"),
        ("oo::configurable create B {}", "::B"),
        ("oo::abstract create C {}", "::C"),
        ("oo::singleton create D {}", "::D"),
        ("snit::type E {}", "::E"),
        ("snit::widget F {}", "::F"),
        ("snit::widgetadaptor G {}", "::G"),
        ("itcl::class H { variable x }", "::H"),
    ] {
        let result = tcl_compiler::signature_scan::extract_signatures(
            src,
            tcl_registry::model::ingress::static_context_for("")
                .commands()
                .facts(),
        );
        assert!(
            result.classes.contains_key(key),
            "{src} should record class {key}"
        );
    }
}

#[test]
fn qualified_definer_spellings_resolve_to_the_same_specs() {
    crate::install_surfaces();
    // The former name list carried a `::`-doubled variant of every
    // definer; the registry lookup's canonical leading-`::` fallback
    // covers them instead.
    for (src, key) in [
        ("::oo::class create A {}", "::A"),
        ("::oo::configurable create B {}", "::B"),
        ("::oo::abstract create C {}", "::C"),
        ("::oo::singleton create D {}", "::D"),
        ("::snit::type E {}", "::E"),
        ("::snit::widget F {}", "::F"),
        ("::snit::widgetadaptor G {}", "::G"),
        ("::itcl::class H { variable x }", "::H"),
    ] {
        let result = tcl_compiler::signature_scan::extract_signatures(
            src,
            tcl_registry::model::ingress::static_context_for("")
                .commands()
                .facts(),
        );
        assert!(
            result.classes.contains_key(key),
            "{src} should record class {key}"
        );
    }
}

#[test]
fn qualified_proc_spelling_recognised() {
    crate::install_surfaces();
    // `::proc` names the same global command as `proc`; canonical
    // registry resolution recognises it where the former name list
    // did not.
    let result = tcl_compiler::signature_scan::extract_signatures(
        "::proc foo {} {}",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::foo"));
}

#[test]
fn braced_body_non_definer_not_treated_as_definer() {
    crate::install_surfaces();
    // FP guard: a non-definer command with a braced trailing body must
    // record neither a class nor a proc.
    let result = tcl_compiler::signature_scan::extract_signatures(
        "dict for {k v} $d { puts $k }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.classes.is_empty());
    assert!(result.procs.is_empty());
}

#[test]
fn oo_define_extension_not_a_class_definer() {
    crate::install_surfaces();
    // FP guard: `oo::define` shares the TclOO definition-body grammar
    // but extends an existing class — the metaclass-trait gate must
    // keep it from minting a class named after its target.
    let result = tcl_compiler::signature_scan::extract_signatures(
        "oo::define Shape { method area {} {} }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.classes.is_empty());
}

#[test]
fn oo_object_instance_creation_not_a_class_definer() {
    crate::install_surfaces();
    // FP guard: `oo::object` carries the metaclass trait but no
    // definition body — `oo::object create obj` makes an instance, not
    // a class.
    let result = tcl_compiler::signature_scan::extract_signatures(
        "oo::object create obj",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.classes.is_empty());
}

#[test]
fn top_level_proc_emits_invocation_and_record() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "proc foo {} { set x 1 }",
        tcl_registry::model::ingress::static_context_for("")
            .commands()
            .facts(),
    );
    assert!(result.procs.contains_key("::foo"));
    // command_invocations should contain at least the top-level "proc"
    // invocation; the body's "set" stays uninvoked since handle_proc
    // does not recurse into the body.
    let names: Vec<&str> = result
        .command_invocations
        .iter()
        .map(|inv| inv.name.as_str())
        .collect();
    assert_eq!(names, ["proc"]);
}
