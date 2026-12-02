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

//! Moved from `tcl-compiler/src/signature_scan/mod.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::signature_scan::types::SignatureScanResult;
use tcl_compiler::signature_scan::*;
use tcl_registry::CommandRegistry;

fn run(src: &str) -> SignatureScanResult {
    let registry = CommandRegistry::build_default();
    extract_signatures(src, registry.facts())
}

#[test]
fn signatures_keep_literal_colon_names_and_namespace_components() {
    crate::install_surfaces();
    let result = run(
        "namespace eval : {proc p {} {}; proc : {} {}; namespace eval x {proc q {} {}}}; namespace eval a {proc : {} {}}",
    );
    assert_eq!(result.procs[":::::p"].name, "p");
    assert_eq!(result.procs["::::::"].name, ":");
    assert_eq!(result.procs["::a:::"].name, ":");
    assert_eq!(result.procs[":::::x::q"].name, "q");
    assert!(!result.procs.contains_key("::p"));
}

#[test]
fn signature_publication_keys_match_six_native_namespace_controls() {
    crate::install_surfaces();
    let source = "namespace eval : {proc p {} {}; puts [namespace which -command p]}\nnamespace eval a:::b {proc q {} {}; puts [namespace which -command q]}";
    let mut engines: Vec<_> = tcl_test_support::required_tclshs(&tcl_dialect::TclVersion::ALL)
        .unwrap()
        .into_iter()
        .map(|interpreter| {
            (
                interpreter.version.dialect_profile_name().to_owned(),
                interpreter.path,
            )
        })
        .collect();
    if let Some(jim) = tcl_test_support::locate_jimsh().unwrap() {
        engines.push(("jim".to_owned(), jim.path));
    }
    for (engine, path) in engines {
        let profile =
            tcl_compiler::environment_ingress::resolve_environment(&engine).analyser_profile();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let result = extract_signatures(source, registry.facts());
        let outcome = tcl_test_support::run_script(&path, source.as_bytes()).unwrap();
        let actual = outcome.strict_text().unwrap();
        let keys: Vec<_> = actual.lines().collect();
        assert_eq!(keys.len(), 2, "{engine}");
        assert_eq!(result.procs.len(), 2, "{engine}");
        for key in keys {
            // Jim's command table compares keys without every leading
            // colon, so `namespace which`'s `:::::p` names the `::p` slot.
            let key = if engine == "jim" {
                format!("::{}", key.trim_start_matches(':'))
            } else {
                key.to_owned()
            };
            assert!(
                result.procs.contains_key(&key),
                "{engine}: {key}, {:?}",
                result.procs
            );
        }
    }
}

#[test]
fn signature_names_keep_jim_flat_keys_and_old_c_creation_rejections() {
    crate::install_surfaces();
    let source = "namespace eval a:::b {proc p {} {}; rename p q:::r; alias alias:::name q:::r}; namespace eval : {proc : {} {}}";
    let jim = CommandRegistry::build_default().project_for_profile(
        tcl_compiler::environment_ingress::resolve_environment("jim").analyser_profile(),
    );
    let result = extract_signatures(source, jim.facts());
    assert!(result.procs.contains_key("::a:::b::p"));
    assert!(result.renames.contains_key("::a:::b::q:::r"));
    assert!(result.command_aliases.contains_key("::alias:::name"));
    for version in ["tcl8.4", "tcl8.5"] {
        let registry = CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find(version).unwrap());
        let result = extract_signatures(source, registry.facts());
        assert!(result.procs.contains_key("::a::b::p"));
        assert!(!result.procs.contains_key("::::::"));
    }
}

fn for_engine(engine: &str, source: &str) -> SignatureScanResult {
    let profile = tcl_compiler::environment_ingress::resolve_environment(engine).analyser_profile();
    extract_signatures(
        source,
        CommandRegistry::build_default()
            .project_for_profile(profile)
            .facts(),
    )
}

#[test]
fn reported_colon_tail_preserves_selected_slot_and_body_scope() {
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::namespace::SignatureNamespaceScope;
    crate::install_surfaces();
    let source = "namespace eval N {proc :f {} {return [namespace current]}}";
    for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let result = for_engine(engine, source);
        let declaration = &result.procs["::N:::f"];
        let namespace = SignatureNamespaceScope::C(ByteNamespacePath::from_segments(["N"]));
        assert_eq!(declaration.body_namespace, namespace, "{engine}");
        assert_eq!(declaration.name, ":f", "{engine}");
        assert_eq!(declaration.source_spelling(), None, "{engine}");
        let policy = declaration.source_name.as_ref().unwrap().policy();
        assert_eq!(
            result.procedures_for_written_name(&namespace, ":f", Some(policy)),
            [declaration]
        );
        assert_eq!(
            result.procedures_for_written_name(&namespace, "::N:::f", Some(policy)),
            [] as [&tcl_compiler::signature_scan::types::SignatureProc; 0]
        );
    }
    for engine in ["tcl8.4", "tcl8.5"] {
        assert!(
            for_engine(engine, source).procedure_declarations.is_empty(),
            "{engine}"
        );
    }
    let jim = for_engine("jim", source);
    let declaration = &jim.procs["::N:::f"];
    assert_eq!(
        declaration.body_namespace,
        SignatureNamespaceScope::Jim(b"N:".as_slice().into())
    );
}

#[test]
fn equal_reports_keep_distinct_original_declaration_slots() {
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::namespace::SignatureNamespaceScope;
    crate::install_surfaces();
    let source = "namespace eval a: {namespace eval b {proc p {} {return FIRST}}}; namespace eval a {namespace eval :b {proc p {} {return SECOND}}}";
    for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let result = for_engine(engine, source);
        assert_eq!(result.procedure_declarations.len(), 2, "{engine}");
        assert!(!result.procs.contains_key("::a:::b::p"), "{engine}");
        assert_ne!(
            result.procedure_declarations[0].source_name,
            result.procedure_declarations[1].source_name
        );
        for (index, components) in [["a:", "b"], ["a", ":b"]].into_iter().enumerate() {
            let scope = SignatureNamespaceScope::C(ByteNamespacePath::from_segments(components));
            let declaration = &result.procedure_declarations[index];
            assert_eq!(declaration.body_namespace, scope);
            let policy = declaration.source_name.as_ref().unwrap().policy();
            assert_eq!(
                result.procedures_for_written_name(&scope, "p", Some(policy)),
                [declaration]
            );
            assert_eq!(declaration.source_spelling(), None);
        }
    }
    let jim = for_engine("jim", source);
    assert_eq!(jim.procedure_declarations.len(), 2);
    assert_eq!(
        jim.procedure_declarations[0].source_name,
        jim.procedure_declarations[1].source_name
    );
    assert_eq!(
        jim.procs["::a:::b::p"].body_range,
        jim.procedure_declarations[1].body_range
    );
}

#[test]
fn alias_target_report_keeps_original_slot_without_global_spelling() {
    use types::SignatureCommandAliasTarget;
    crate::install_surfaces();
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let result = for_engine(engine, "interp alias {} A {} :target");
        let target = &result.command_aliases["::A"].target;
        let policy = result.command_aliases["::A"]
            .source_name
            .as_ref()
            .unwrap()
            .policy();
        let selected = target.selected_global_name(Some(policy)).unwrap();
        assert!(selected.slot().namespace.is_root(), "{engine}");
        assert_eq!(selected.slot().simple.as_bytes(), b":target", "{engine}");
        assert_eq!(
            target.reported_global_key(Some(policy)).as_deref(),
            Some(":::target"),
            "{engine}"
        );
        assert_eq!(target.checked_global_key(Some(policy)), None, "{engine}");
        let absolute = SignatureCommandAliasTarget::WrittenGlobal(":::target".to_owned());
        assert_ne!(
            absolute.selected_global_name(Some(policy)),
            Some(selected),
            "{engine}"
        );
    }
}

#[test]
fn jim_alias_keeps_caller_lookup_without_global_target_projection() {
    crate::install_surfaces();
    let result = for_engine("jim", "namespace eval N {alias alias:::name target baked}");
    let alias = &result.command_aliases["::alias:::name"];
    assert_eq!(
        alias.target,
        types::SignatureCommandAliasTarget::WrittenCaller("target".to_owned())
    );
    assert_eq!(alias.extras, ["baked"]);
    assert_eq!(
        alias.target.selected_global_name(
            alias
                .source_name
                .as_ref()
                .map(scope::SignatureSourceCommand::policy)
        ),
        None
    );
    assert_eq!(
        alias.target.reported_global_key(
            alias
                .source_name
                .as_ref()
                .map(scope::SignatureSourceCommand::policy)
        ),
        None
    );
    assert_eq!(
        alias.target.checked_global_key(
            alias
                .source_name
                .as_ref()
                .map(scope::SignatureSourceCommand::policy)
        ),
        None
    );
    assert!(
        for_engine("jim", "interp alias {} alias:::name {} target")
            .command_aliases
            .is_empty()
    );
    assert!(
        for_engine("jim", "alias a $target")
            .command_aliases
            .is_empty()
    );
}

#[test]
fn proc_only() {
    crate::install_surfaces();
    let r = run("proc foo {} {}");
    assert!(r.procs.contains_key("::foo"));
    assert_eq!(r.classes.len(), 0);
    assert_eq!(r.command_invocations.len(), 1);
}

#[test]
fn opt_proc_records_real_args_only_arity_not_optlists_own_words() {
    crate::install_surfaces();
    // Background-scan half: this module feeds
    // cross-file arity checking (`arity::arity_of`), independently of
    // the full analyser's own `AnalyserHookId::OptProc` fix — a
    // generic `Traits::DEFINES_PROCEDURE` dispatch here would
    // otherwise reuse `handle_proc`'s literal
    // `parse_param_list(&texts[2])` and record `optlist`'s own
    // descriptor words as the arity-relevant params, misreporting a
    // cross-file caller's true (unconstrained) argument count.
    let r = run("tcl::OptProc greet {child -use -display} { return $child }");
    let proc = r.procs.get("::greet").expect("greet recorded");
    assert_eq!(
        proc.params
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["args"],
        "{:?}",
        proc.params
    );
}

#[test]
fn class_only() {
    crate::install_surfaces();
    let r = run("oo::class create MyCls { method foo {} {} }");
    assert!(r.classes.contains_key("::MyCls"));
    assert_eq!(r.procs.len(), 0);
}

#[test]
fn namespace_eval_with_inner_proc() {
    crate::install_surfaces();
    let r = run("namespace eval ns { proc inner {} {} }");
    assert!(r.procs.contains_key("::ns::inner"));
}

#[test]
fn package_require_and_source() {
    crate::install_surfaces();
    let r = run("package require Tcl 8.6\nsource /a/b.tcl");
    assert_eq!(r.package_requires.len(), 1);
    assert_eq!(r.package_requires[0].name, "Tcl");
    assert_eq!(r.source_targets.len(), 1);
    assert!(r.source_targets[0].is_literal);
}

#[test]
fn interp_alias_local_recorded() {
    crate::install_surfaces();
    let r = run("interp alias {} myalias {} puts hello");
    assert!(r.command_aliases.contains_key("::myalias"));
}

#[test]
fn rename_recorded_qualified_and_namespaced() {
    crate::install_surfaces();
    let r = run("rename puts my_puts\nnamespace eval ns { rename set my_set }");
    assert!(r.renames.contains_key("::my_puts"));
    assert_eq!(r.renames["::my_puts"].target, "puts");
    assert!(r.renames.contains_key("::ns::my_set"));
}

#[test]
fn rename_to_empty_deletes_not_recorded() {
    crate::install_surfaces();
    let r = run("rename puts {}");
    assert_eq!(r.renames.len(), 0);
}

#[test]
fn tcllib_factory_wrapper_emits_synthetic_proc() {
    crate::install_surfaces();
    let src = "
        proc DEFC {name args body} {
            proc $name $args $body
        }
        proc INIT {} {
            DEFC ChildA {x} {return 1}
            DEFC ChildB {y} {return 2}
        }
    ";
    let r = run(src);
    // The wrapper itself + the INIT proc are real.
    assert!(r.procs.contains_key("::DEFC"));
    assert!(r.procs.contains_key("::INIT"));
    // Synthetic factory-emitted procs should be present too.
    assert!(r.procs.contains_key("::ChildA"));
    assert!(r.procs.contains_key("::ChildB"));
    // Synthetic procs have empty params (per-call arg map is
    // not statically known).
    assert_eq!(
        r.procs["::ChildA"].params,
        [] as [tcl_compiler::signature_scan::types::ParamDef; 0]
    );
}
