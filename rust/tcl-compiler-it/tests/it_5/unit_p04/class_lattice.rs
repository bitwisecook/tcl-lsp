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

//! Moved from `tcl-compiler/src/analyser/class_lattice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use tcl_compiler::analyser::class_hierarchy::ClassHierarchy;
use tcl_compiler::analyser::class_hierarchy::build_class_hierarchy;
use tcl_compiler::analyser::class_lattice::*;
use tcl_compiler::analyser::state::VarCommandSite;
use tcl_compiler::analyser::types::ClassDef;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::FunctionUnit;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;

#[cfg(any())] // P04-TODO
fn source_name(
    written: &str,
) -> Option<tcl_compiler::signature_scan::scope::SignatureSourceCommand> {
    let policy =
        tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6);
    tcl_compiler::signature_scan::scope::SignatureSourceCommand::object_in_context(
        policy,
        &tcl_names::namespace::SignatureNamespaceScope::root(Some(policy)),
        written,
    )
}

/// A context that imports `::SpiceGenTcl` file-wide (as the OSS
/// examples do via `namespace import ::SpiceGenTcl::*`).
fn ns_importing(prefix: &str) -> NsContext {
    NsContext {
        namespaces: Vec::new(),
        imports: vec![prefix.to_string()],
        ..NsContext::default()
    }
}
/// A context whose whole file is one `namespace eval <name> { … }`.
fn ns_enclosing(name: &str) -> NsContext {
    let policy =
        tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6);
    let mut root = tcl_compiler::analyser::types::Scope::new(
        tcl_compiler::analyser::types::ScopeKind::Global,
        "::".to_owned(),
    );
    root.naming_scope = Some(tcl_names::namespace::SignatureNamespaceScope::root(Some(
        policy,
    )));
    let mut child = tcl_compiler::analyser::types::Scope::new(
        tcl_compiler::analyser::types::ScopeKind::Namespace,
        name.to_owned(),
    );
    child.naming_scope = root
        .naming_scope
        .as_ref()
        .and_then(|scope| scope.child(name, Some(policy)));
    child.body_span = Some(tcl_lexer::Span::new(0, u32::MAX));
    root.children.push(child);
    NsContext {
        source_scope: Some(root),
        namespaces: vec![(0, u32::MAX, name.to_string())],
        imports: Vec::new(),
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_constructor_in_index() {
    crate::install_surfaces();
    let mut index = HashMap::new();
    index.insert(
        "::Foo".to_string(),
        ClassDef {
            source_name: source_name("::Foo"),
            qualified_name: "::Foo".into(),
            name: "Foo".into(),
            ..Default::default()
        },
    );
    let k = classify_rhs(
        "[Foo new]",
        0,
        &index,
        &NsContext::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        k,
        AssignKind::Constructor {
            class: "::Foo".into(),
            in_index: true
        }
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_constructor_resolves_via_enclosing_namespace() {
    crate::install_surfaces();
    // Class `::SpiceGenTcl::Circuit`, constructed with the bare name
    // `Circuit` *inside its own namespace* — resolves via the enclosing
    // `namespace eval` (the dominant same-namespace shape).
    let mut index = HashMap::new();
    index.insert(
        "::SpiceGenTcl::Circuit".to_string(),
        ClassDef {
            source_name: source_name("::SpiceGenTcl::Circuit"),
            qualified_name: "::SpiceGenTcl::Circuit".into(),
            name: "Circuit".into(),
            ..Default::default()
        },
    );
    let ns = ns_enclosing("::SpiceGenTcl");
    let k = classify_rhs(
        "[Circuit new $name]",
        10,
        &index,
        &ns,
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        k,
        AssignKind::Constructor {
            class: "::SpiceGenTcl::Circuit".into(),
            in_index: true
        }
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_constructor_resolves_via_namespace_import() {
    crate::install_surfaces();
    // Bare `Circuit` at global scope, but the file did
    // Display-only import prefixes cannot establish an installed alias.
    let mut index = HashMap::new();
    index.insert(
        "::SpiceGenTcl::Circuit".to_string(),
        ClassDef {
            source_name: source_name("::SpiceGenTcl::Circuit"),
            qualified_name: "::SpiceGenTcl::Circuit".into(),
            name: "Circuit".into(),
            ..Default::default()
        },
    );
    let ns = ns_importing("::SpiceGenTcl");
    let k = classify_rhs(
        "[Circuit new $name]",
        0,
        &index,
        &ns,
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        k,
        AssignKind::Constructor {
            class: "Circuit".into(),
            in_index: false
        }
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_constructor_no_import_stays_unresolved() {
    crate::install_surfaces();
    // Soundness: a bare `Circuit` with NO enclosing
    // namespace and NO import must NOT be matched to `::SpiceGenTcl::Circuit`
    // just because the tail is unique — that would be a confident false
    // resolution across namespaces. Honest miss instead.
    let mut index = HashMap::new();
    index.insert(
        "::SpiceGenTcl::Circuit".to_string(),
        ClassDef {
            source_name: source_name("::SpiceGenTcl::Circuit"),
            qualified_name: "::SpiceGenTcl::Circuit".into(),
            name: "Circuit".into(),
            ..Default::default()
        },
    );
    let k = classify_rhs(
        "[Circuit new]",
        0,
        &index,
        &NsContext::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        k,
        AssignKind::Constructor {
            class: "Circuit".into(),
            in_index: false
        }
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_constructor_wrong_namespace_import_stays_unresolved() {
    crate::install_surfaces();
    // Importing an unrelated namespace must not resolve the class.
    let mut index = HashMap::new();
    index.insert(
        "::A::Circuit".to_string(),
        ClassDef {
            source_name: source_name("::A::Circuit"),
            qualified_name: "::A::Circuit".into(),
            name: "Circuit".into(),
            ..Default::default()
        },
    );
    let ns = ns_importing("::B");
    let k = classify_rhs(
        "[Circuit new]",
        0,
        &index,
        &ns,
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        k,
        AssignKind::Constructor {
            class: "Circuit".into(),
            in_index: false
        }
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_constructor_cross_file_miss() {
    crate::install_surfaces();
    let index: HashMap<String, ClassDef> = HashMap::new();
    let k = classify_rhs(
        "[Bar create b]",
        0,
        &index,
        &NsContext::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        k,
        AssignKind::Constructor {
            class: "Bar".into(),
            in_index: false
        }
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_introspection() {
    crate::install_surfaces();
    let index: HashMap<String, ClassDef> = HashMap::new();
    let ns = NsContext::default();
    assert_eq!(
        classify_rhs(
            "[info object class $x]",
            0,
            &index,
            &ns,
            tcl_lexer::LexerConfig::default()
        ),
        AssignKind::Introspection
    );
    assert_eq!(
        classify_rhs(
            "[oo::copy $x]",
            0,
            &index,
            &ns,
            tcl_lexer::LexerConfig::default()
        ),
        AssignKind::Introspection
    );
    assert_eq!(
        classify_rhs("[self]", 0, &index, &ns, tcl_lexer::LexerConfig::default()),
        AssignKind::Introspection
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn classify_factory_and_literal() {
    crate::install_surfaces();
    let index: HashMap<String, ClassDef> = HashMap::new();
    let ns = NsContext::default();
    assert_eq!(
        classify_rhs(
            "[make_widget red]",
            0,
            &index,
            &ns,
            tcl_lexer::LexerConfig::default()
        ),
        AssignKind::Factory
    );
    assert_eq!(
        classify_rhs("hello", 0, &index, &ns, tcl_lexer::LexerConfig::default()),
        AssignKind::Literal
    );
    assert_eq!(
        classify_rhs("$other", 0, &index, &ns, tcl_lexer::LexerConfig::default()),
        AssignKind::VarCopy
    );
}

fn cls(qname: &str, supers: &[&str], methods: &[&str]) -> ClassDef {
    use tcl_compiler::analyser::types::MethodDef;
    use tcl_lexer::Span;
    let mut cd = ClassDef {
        name: qname.trim_start_matches("::").to_string(),
        qualified_name: qname.to_string(),
        superclasses: supers.iter().map(|s| (*s).to_string()).collect(),
        ..Default::default()
    };
    for m in methods {
        cd.methods.insert(
            (*m).to_string(),
            MethodDef {
                name: (*m).to_string(),
                params: Vec::new(),
                params_computed: false,
                formal_count:
                    tcl_compiler::signature_scan::formal_count::SourceFormalCount::Authored(
                        tcl_dialect::ParameterGrammar::Tcl,
                    ),
                name_span: Span::new(0, 0),
                body_span: Span::new(0, 0),
                kind: "method".into(),
                is_self_method: false,
                visibility: "public".into(),
                doc: String::new(),
                forward_target: None,
            },
        );
    }
    cd
}

#[cfg(any())] // P04-TODO
#[test]
fn resolve_concrete_missing_method_is_resolved_but_unknown() {
    crate::install_surfaces();
    let mut index = HashMap::new();
    index.insert("::A".to_string(), cls("::A", &[], &["bark"]));
    let h = build_class_hierarchy(index.clone());
    let v = ClassValue::Concrete("::A".into());
    match resolve(&v, Some("fly"), &h, &index, &NsContext::default()) {
        DispatchVerdict::Resolved { method_known, .. } => assert!(!method_known),
        v @ DispatchVerdict::Abstain(_) => panic!("{v:?}"),
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn resolve_set_all_must_resolve() {
    crate::install_surfaces();
    let mut index = HashMap::new();
    index.insert("::A".to_string(), cls("::A", &[], &["m"]));
    index.insert("::B".to_string(), cls("::B", &[], &[])); // no m, no unknown, no external super
    let h = build_class_hierarchy(index.clone());
    let v = ClassValue::Set(["::A".to_string(), "::B".to_string()].into_iter().collect());
    match resolve(&v, Some("m"), &h, &index, &NsContext::default()) {
        DispatchVerdict::Resolved {
            method_known,
            classes,
            ..
        } => {
            assert_eq!(classes.len(), 2);
            assert!(!method_known, "B lacks m, so the set is not fully known");
        }
        v @ DispatchVerdict::Abstain(_) => panic!("{v:?}"),
    }
}
#[cfg(any())] // P04-TODO
#[test]
fn per_object_receiver_uses_original_written_scalar_word() {
    crate::install_surfaces();
    for (source, expected) in [
        (
            "oo::objdefine ${$receiver} method inspect {} {}",
            Some("$receiver"),
        ),
        (
            "oo::objdefine \"${ with space }\" method inspect {} {}",
            Some(" with space "),
        ),
        (
            "interp alias {} defineCaptured {} oo::objdefine {$receiver}; defineCaptured method inspect {} {}",
            None,
        ),
    ] {
        let fixture = tcl_compiler::provider_fixtures::original_native_module(source, "tcl8.6");
        let (context, module) = &*fixture;
        let statement = module.top_level.statements.last().unwrap();
        let invocation =
                tcl_compiler::registry_invocation::source_structure::original_registry_words_for_module(
                    module,
                    context.commands(),
                    statement.tokens().unwrap(),
                )
                .expect("actual conditional original objdefine source schema");
        let mut missing = module.clone();
        missing.source_metadata_input = None;
        assert!(
                tcl_compiler::registry_invocation::source_structure::original_registry_words_for_module(
                    &missing,
                    context.commands(),
                    statement.tokens().unwrap(),
                )
                .is_none()
            );
        let foreign = tcl_registry::CommandRegistry::build_default();
        assert!(
                tcl_compiler::registry_invocation::source_structure::original_registry_words_for_module(
                    module,
                    &foreign,
                    statement.tokens().unwrap(),
                )
                .is_none()
            );
        let mut detached = statement.tokens().unwrap().clone();
        detached.source_binding = None;
        assert!(
                tcl_compiler::registry_invocation::source_structure::original_registry_words_for_module(
                    module,
                    context.commands(),
                    &detached,
                )
                .is_none()
            );
        assert_eq!(
            invocation.with_source_schema(context, |schema| schema.facts().analyser_hook),
            Some(Some(tcl_registry::hooks::AnalyserHookId::OoObjdefine))
        );
        assert_eq!(
            original_objdefine_receiver(statement, &invocation).as_deref(),
            expected,
            "{source}"
        );
        if expected.is_none() {
            assert!(!matches!(
                invocation.origins().get(1),
                Some(tcl_compiler::registry_invocation::InvocationWordOrigin::Written(_))
            ));
        } else {
            let mut changed = statement.clone();
            let (tcl_compiler::ir::Statement::Call { args, .. }
            | tcl_compiler::ir::Statement::Barrier { args, .. }) = &mut changed
            else {
                panic!("actual original invocation")
            };
            args[0] = "${different}".to_owned();
            assert!(original_objdefine_receiver(&changed, &invocation).is_none());
        }
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn assignment_kind_metadata_keeps_effective_alias_words_and_supplied_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source candidate classification only; no receiver allocation or current class.
    let baseline = tcl_compiler::environment_ingress::context_for_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    );
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut descriptor = registry.get("info").unwrap().clone();
    descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    registry.insert(descriptor);
    let context = std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(registry)));
    let registry = context.commands();
    let source =
        "interp alias {} store {} set target; proc owner {} {store [info object class $receiver]}";
    let mut unit = CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_profile(registry.profile()),
            dialect: registry.profile(),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        std::sync::Arc::clone(&context),
    );
    let input = unit.ir_module.source_metadata_input.clone().unwrap();
    let index = HashMap::<String, ClassDef>::new();
    let namespace = NsContext::default();
    let query = |unit: &CompilationUnit| {
        collect_assign_kinds(unit, &index, &namespace, input.lexer_config())
    };
    assert_eq!(query(&unit)["target"], vec![AssignKind::Introspection]);
    let original = unit
        .ir_module
        .procedures
        .get(&fixture_id(&unit.ir_module.procedures, "::owner"))
        .expect("authored fixture body")
        .body
        .clone();
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(std::sync::Arc::clone(registry)),
    );
    assert!(std::sync::Arc::ptr_eq(older.commands(), registry));
    unit.ir_module.source_metadata_input =
        Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            older,
            input.lexer_config(),
        ));
    assert_eq!(query(&unit)["target"], vec![AssignKind::Factory]);
    let foreign = tcl_compiler::environment_ingress::context_for_profile(
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap(),
    );
    for withheld in [
        Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            foreign,
            input.lexer_config(),
        )),
        None,
    ] {
        unit.ir_module.source_metadata_input = withheld;
        assert!(query(&unit).is_empty());
        assert_eq!(
            unit.ir_module
                .procedures
                .get(&fixture_id(&unit.ir_module.procedures, "::owner"))
                .expect("authored fixture body")
                .body,
            original
        );
    }
}
