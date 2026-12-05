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
use std::collections::HashSet;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::object_types::*;
use tcl_core_types::BodyFrameId;
use tcl_registry::CommandRegistry;

fn provided_unit(
    source: &str,
    providers: &[crate::unit_support::provider_fixtures::Provider],
) -> (CommandRegistry, CompilationUnit) {
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let entry = crate::unit_support::provider_fixtures::entry(&registry, providers);
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::context_for_profile(registry.profile().unwrap())
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let unit = CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_profile(registry.profile()),
            dialect: registry.profile(),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        context,
    );
    (registry, unit)
}

#[test]
fn logical_object_class_unions_require_current_analysis_and_module_inputs() {
    crate::install_surfaces();
    let source = "oo::class create C {method m {} {}}\nset object [C new]\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    let input = analysis.resolved_input.as_ref().unwrap();
    let registry = analysis.resolved_registry().unwrap();
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    );
    let classes = logical_source_object_handle_classes(&unit, registry, &analysis).unwrap();
    assert!(
        classes
            .get("object")
            .is_some_and(|classes| classes.contains("::C"))
    );
    let mut missing = unit.clone();
    missing.ir_module.source_metadata_input = None;
    assert!(logical_source_object_handle_classes(&missing, registry, &analysis).is_none());
    let mut changed = unit.clone();
    changed.source.push(' ');
    assert!(logical_source_object_handle_classes(&changed, registry, &analysis).is_none());
    let foreign =
        tcl_diagnostics::analyser::Analyser::new().analyse("oo::class create D {}", "tcl");
    assert!(logical_source_object_handle_classes(&unit, registry, &foreign).is_none());
    let other = tcl_registry::model::ingress::static_context_for("jim");
    assert!(
        logical_source_object_handle_classes(&unit, other.commands().facts(), &analysis).is_none()
    );
}

#[test]
fn source_positioned_receiver_proofs_do_not_reuse_an_older_object_value() {
    crate::install_surfaces();
    let registry = release_registry();
    let source =
        "oo::class create Pin {}\nset x [Pin new]\n$x retained\nset x 0\nset y $x\n$y stale\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    let retained = u32::try_from(source.find("$x retained").unwrap()).unwrap();
    let stale = u32::try_from(source.find("$y stale").unwrap()).unwrap();
    assert_eq!(
        facts.classes_in_scope(retained, "x"),
        Some(&HashSet::from(["::Pin".to_owned()]))
    );
    assert!(facts.classes_in_scope(stale, "y").is_none(), "{facts:?}");
    let proof = facts
        .physical_type_reads
        .iter()
        .find(|proof| proof.source().span.start() == retained && proof.variable() == "x")
        .expect("the retained read has a closed physical address receipt");
    assert_eq!(proof.candidate_class(), "::Pin");
    assert!(proof.place().cell.is_some());
    assert_eq!(
        facts.physical_type_read_at(proof.frame(), proof.source(), proof.evaluation()),
        Some(proof)
    );
    let mut advisory = facts.clone();
    advisory
        .any_scope
        .insert("y".to_owned(), HashSet::from(["::Pin".to_owned()]));
    advisory.by_scope.insert(
        (
            ObjectFactOwner::Frame(BodyFrameId::Top(cu.ir_module.procedure_ids.module_id())),
            "y".to_owned(),
        ),
        HashSet::from(["::Pin".to_owned()]),
    );
    assert_eq!(advisory.physical_type_reads, facts.physical_type_reads);
    assert!(advisory.classes_in_scope(stale, "y").is_none());
}

#[test]
fn opaque_constructor_cannot_prove_the_original_concrete_class() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "oo::class create Other {}\noo::class create C {constructor {} {oo::objdefine [self] class Other}}\nset object [C new]\n$object method\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    let offset = u32::try_from(source.find("$object method").unwrap()).unwrap();
    assert!(
        facts
            .classes_in_scope(offset, "object")
            .is_none_or(|classes| !classes.contains("::C")),
        "{facts:?}"
    );
    assert!(
        facts.physical_type_reads.iter().all(|proof| {
            proof.source().span.start() != offset || proof.candidate_class() != "::C"
        }),
        "constructor reclassification cannot donate a ::C type-read receipt"
    );
}

#[test]
fn same_cell_reclassification_does_not_prove_the_old_object_class() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "oo::class create C {method valid {} {return C}}\noo::class create B {method valid {} {return B}}\nset object [C new]\noo::objdefine $object class B\n$object valid\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    let offset = u32::try_from(source.rfind("$object valid").unwrap()).unwrap();
    assert!(
        facts
            .classes_in_scope(offset, "object")
            .is_none_or(|classes| !classes.contains("::C")),
        "unchanged variable contents do not preserve the object's class: {facts:?}"
    );
}

#[test]
fn materialised_receiver_reads_do_not_enter_document_offset_queries() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "oo::class create C {method valid {} {return ok}}\nset object [C new]\nset body {$object valid}\neval $body\n";
    let unit = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&unit, registry.facts());
    assert!(
        facts
            .proven_reads
            .iter()
            .all(|read| read.variable != "object"),
        "{facts:?}"
    );
    let original = source.replacen("set body", "$object valid\nset body", 1);
    let unit = CompilationUnit::build_for(&original, registry.facts(), false);
    let facts = object_handle_facts(&unit, registry.facts());
    let offset = u32::try_from(original.find("$object valid").unwrap()).unwrap();
    assert!(
        facts.instance_in_scope(offset, "object").is_some(),
        "{facts:?}"
    );
}

#[test]
fn receiver_read_does_not_preserve_class_across_argument_mutation() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "oo::class create C {method valid {arg} {return C}}\noo::class create B {method valid {arg} {return B}}\nproc mutate {object} {oo::objdefine $object class B; return ARG}\nset object [C new]\n$object valid [mutate $object]\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    let offset = u32::try_from(source.rfind("$object valid").unwrap()).unwrap();
    assert!(
        facts.classes_in_scope(offset, "object").is_none(),
        "a receiver read before argv is not current dispatch proof: {facts:?}"
    );
}

#[test]
fn physical_type_receipts_do_not_close_object_method_dispatch() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "oo::class create C {method valid {} {return ORIGINAL}}\nset object [C new]\noo::objdefine $object method valid {} {return REPLACED}\n$object valid\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    assert!(
        facts
            .physical_type_reads
            .iter()
            .all(PhysicalObjectTypeReadEvidence::object_dispatch_unknown)
    );
}

#[test]
fn replaced_class_command_does_not_seed_factory_provenance() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "oo::class create Pin {}\nrename Pin {}\nproc Pin {args} {return plain}\nset receiver [Pin new]\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    assert!(!facts.any_scope.contains_key("receiver"), "{facts:?}");
}

#[test]
fn bareword_widget_path_is_a_handle() {
    crate::install_surfaces();
    // `ttk::treeview .t` is syntactically identical to the tcllib
    // naming-factory shape (`struct::graph g`) `harvest_unit` already
    // reads generically via `creates_instance_at`/`object_class` — so a
    // Tk widget's bareword path becomes a tracked handle with zero new
    // code in this pass, once the registry declares those two fields.
    let src = "package require Tk\nttk::treeview .t\n.t instate {selected} {}\n";
    let (registry, cu) =
        provided_unit(src, &[crate::unit_support::provider_fixtures::Provider::Tk]);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get(".t").map(|s| s.contains("ttk::treeview")),
        Some(true),
        "`.t` should be a tracked ttk::treeview handle; got {map:?}"
    );
}

#[test]
fn var_captured_widget_path_is_a_handle() {
    crate::install_surfaces();
    let src = "package require Tk\nset lb [listbox .l]\n$lb curselection\n";
    let (registry, cu) =
        provided_unit(src, &[crate::unit_support::provider_fixtures::Provider::Tk]);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("lb").map(|s| s.contains("listbox")),
        Some(true),
        "`lb` should be a tracked listbox handle; got {map:?}"
    );
}

#[test]
fn unprovided_widget_and_container_catalogues_do_not_donate_handles() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for source in [
        "package require Tk\nset receiver [listbox .l]",
        "package require struct::tree\nset receiver [struct::tree]",
    ] {
        let unit = CompilationUnit::build_for(source, registry.facts(), false);
        assert!(!object_handle_classes(&unit, registry.facts()).contains_key("receiver"));
    }
}

#[test]
fn scalar_handle_from_constructor() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let src = "oo::class create Chart {method Xaxis {args} {}}\nset chart [Chart new]\n$chart Xaxis -name x\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("chart").map(|s| s.contains("::Chart")),
        Some(true),
        "chart should retain its actual declared constructor candidate; got {map:?}"
    );
    let unprovided = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for(
        "set chart [ticklecharts::chart new]\n$chart Xaxis -name x",
        unprovided.facts(),
        false,
    );
    assert!(!object_handle_classes(&unit, unprovided.facts()).contains_key("chart"));
}

#[test]
fn registry_naming_factory_handles() {
    crate::install_surfaces();
    // A registry object-factory names its instance either positionally
    // (`struct::graph g`) or as a substitution result (`set g [struct::graph]`)
    // — both must be tracked as `struct::graph` handles for `$g walk …`
    // method-callback resolution.
    for (src, key) in [
        ("struct::graph myG\nmyG walk root -command cb\n", "myG"),
        ("set g [struct::graph]\n$g walk root -command cb\n", "g"),
        ("struct::tree myT\nmyT walkproc root cb\n", "myT"),
    ] {
        let source = format!("package require struct::graph\npackage require struct::tree\n{src}");
        let (registry, cu) = provided_unit(
            &source,
            &[
                crate::unit_support::provider_fixtures::Provider::Graph,
                crate::unit_support::provider_fixtures::Provider::Tree,
            ],
        );
        let map = object_handle_classes(&cu, registry.facts());
        let class = if src.contains("tree") {
            "struct::tree"
        } else {
            "struct::graph"
        };
        assert_eq!(
            map.get(key).map(|s| s.contains(class)),
            Some(true),
            "`{src}` should track {key} as a {class} handle; got {map:?}"
        );
    }
}

#[test]
fn normal_callable_return_types_do_not_require_a_tcloo_class() {
    use crate::unit_support::provider_fixtures::Provider;
    crate::install_surfaces();
    for (prelude, providers, expected) in [
        (
            "",
            vec![Provider::Tree],
            Some(tcl_registry::TclType::Object),
        ),
        ("", vec![], None),
        (
            "rename ::struct::tree ::savedTree; proc ::struct::tree args {return ordinary}\n",
            vec![Provider::Tree],
            Some(tcl_registry::TclType::String),
        ),
    ] {
        let source = format!(
            "package require struct::tree\n{prelude}proc make {{}} {{return [struct::tree]}}\nmake\n"
        );
        let (registry, unit) = provided_unit(&source, &providers);
        let facts = object_handle_facts(&unit, registry.facts());
        let result = unit
            .ir_module
            .top_level
            .statements
            .last()
            .and_then(|statement| {
                unit.ir_module
                    .top_level
                    .retained_source_tokens_for_statement(statement)
            })
            .and_then(|tokens| tokens.source_binding())
            .and_then(
                tcl_binding::command_binding::SourceInvocationBinding::proved_execution_target,
            )
            .and_then(|target| facts.normal_procedure_result(target))
            .and_then(tcl_model::types::TypeLattice::tcl_type);
        assert_eq!(
            result,
            expected,
            "{source}; units={:?}",
            unit.procedures
                .iter()
                .map(|(name, unit)| (name, &unit.return_type))
                .collect::<Vec<_>>()
        );
        assert!(
            !facts.returns_object.contains_key(
                unit.ir_module
                    .procedures
                    .unique_display("::make")
                    .unwrap()
                    .0
            )
        );
        assert_eq!(
            facts.proven_reads,
            [] as [tcl_compiler::object_types::ObjectHandleRead; 0]
        );
    }
}

#[test]
fn normal_return_type_receipts_do_not_follow_a_reused_proc_name() {
    crate::install_surfaces();
    let source = "proc make {} {return 1}\nmake\nproc make {} {return ordinary}\nmake\n";
    let (registry, unit) = provided_unit(source, &[]);
    let facts = object_handle_facts(&unit, registry.facts());
    let calls = unit
        .ir_module
        .top_level
        .statements
        .iter()
        .filter_map(|statement| {
            let tokens = unit
                .ir_module
                .top_level
                .retained_source_tokens_for_statement(statement)?;
            let target = tokens.source_binding()?.proved_execution_target()?;
            (target.kind == tcl_names::command::BindingKind::Proc).then(|| {
                facts
                    .normal_procedure_result(target)
                    .and_then(tcl_model::types::TypeLattice::tcl_type)
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            Some(tcl_registry::TclType::Int),
            Some(tcl_registry::TclType::String)
        ]
    );
}

#[test]
fn normal_naming_factory_candidates_require_the_actual_loaded_handler() {
    use crate::unit_support::provider_fixtures::Provider;
    crate::install_surfaces();
    let create = "package require struct::graph\nstruct::graph g\n";
    let (registry, loaded) = provided_unit(create, &[Provider::Graph]);
    let candidates = object_handle_classes(&loaded, registry.facts());
    assert!(
        candidates
            .get("g")
            .is_some_and(|classes| classes.contains("struct::graph"))
    );
    // Nominal candidates do not fabricate physical variable/object reads.
    assert_eq!(
        object_handle_facts(&loaded, registry.facts()).proven_reads,
        [] as [tcl_compiler::object_types::ObjectHandleRead; 0]
    );

    let (registry, unprovided) = provided_unit(create, &[]);
    assert!(!object_handle_classes(&unprovided, registry.facts()).contains_key("g"));

    let source = "package require struct::graph\nrename ::struct::graph ::savedGraph\nproc ::struct::graph args {return DECOY}\nstruct::graph g\n";
    let (registry, replaced) = provided_unit(source, &[Provider::Graph]);
    assert!(!object_handle_classes(&replaced, registry.facts()).contains_key("g"));
}

#[test]
fn retained_procedure_factory_candidates_do_not_require_an_executable_unit() {
    use crate::unit_support::provider_fixtures::Provider;
    crate::install_surfaces();
    for (prelude, providers, expected) in [
        ("", vec![Provider::Graph], true),
        ("", vec![], false),
        (
            "rename ::struct::graph ::savedGraph; proc ::struct::graph args {return DECOY}\n",
            vec![Provider::Graph],
            false,
        ),
    ] {
        let source = format!(
            "package require struct::graph\n{prelude}proc build {{}} {{struct::graph g; g node insert root}}\nbuild\n"
        );
        let (registry, unit) = provided_unit(&source, &providers);
        assert_eq!(
            object_handle_classes(&unit, registry.facts()).contains_key("g"),
            expected,
            "{source}"
        );
        assert_eq!(
            object_handle_facts(&unit, registry.facts()).proven_reads,
            [] as [tcl_compiler::object_types::ObjectHandleRead; 0]
        );
    }
}

#[test]
fn registry_factory_operator_form_binds_nothing() {
    crate::install_surfaces();
    // `struct::graph = $serial` puts a deserialise *operator* (`=`) in the
    // `?name?` slot — it names no object command, so neither
    // `object_handle_classes` nor the analyser's `instance_classes` may bind
    // it (a bogus `=` handle would suppress real W123/W307 and mis-resolve a
    // command literally named `=`).
    let registry = CommandRegistry::build_default();
    for op in ["=", ":=", "as", "deserialize"] {
        let src = format!("struct::graph {op} $serial\n");
        let cu = CompilationUnit::build_for(&src, registry.facts(), false);
        assert!(
            !object_handle_classes(&cu, registry.facts()).contains_key(op),
            "`struct::graph {op}` must not track `{op}` as an object handle"
        );
        let r = tcl_diagnostics::analyser::Analyser::new().analyse(&src, "tcl9.0");
        assert!(
            !r.instance_classes.contains_key(op),
            "`struct::graph {op}` must not bind `{op}` in instance_classes"
        );
    }
}

#[test]
fn non_constructor_assignment_is_not_a_handle() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let src = "set x [expr {1 + 2}]\nset y hello\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert!(
        map.is_empty(),
        "no object handles expected for non-constructor assignments; got {map:?}"
    );
}

#[test]
fn interproc_param_from_object_arg_is_a_handle() {
    crate::install_surfaces();
    // `set p [Pin new]; connect $p` — the object flows into `connect`'s
    // parameter `dev`, so `$dev method …` in the body resolves (the
    // param-receiver case the mro_eval experiment measured as 60% of ⊤).
    let registry = release_registry();
    let src = "oo::class create Pin { method cfg {args} {} }\n\
                   proc connect {dev} { $dev cfg }\n\
                   set p [Pin new]\n\
                   connect $p\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("dev").map(|s| s.contains("::Pin")),
        Some(true),
        "connect's param `dev` should be a ::Pin handle; got {map:?}"
    );
}

#[test]
fn interproc_param_flows_through_call_chain() {
    crate::install_surfaces();
    // `a $p` → `b $x` → `$y cfg`: the class flows two hops through the
    // fixpoint, so the innermost param `y` is a ::Pin handle.
    let registry = release_registry();
    let src = "oo::class create Pin { method cfg {args} {} }\n\
                   proc a {x} { b $x }\n\
                   proc b {y} { $y cfg }\n\
                   set p [Pin new]\n\
                   a $p\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("y").map(|s| s.contains("::Pin")),
        Some(true),
        "the class should flow a→b so `y` is a ::Pin handle; got {map:?}"
    );
}

#[test]
fn aliasing_copies_handle_class() {
    crate::install_surfaces();
    // `set a [Pin new]; set b $a` — the plain var-ref assignment aliases
    // `a`'s class onto `b`, so `$b method …` resolves (VTA assignment edge).
    let registry = release_registry();
    let src = "oo::class create Pin { method cfg {args} {} }\n\
                   set a [Pin new]\n\
                   set b $a\n\
                   $b cfg\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("b").map(|s| s.contains("::Pin")),
        Some(true),
        "`b` should alias `a`'s ::Pin class; got {map:?}"
    );
}

#[test]
fn child_constructor_arguments_do_not_require_the_parent_assignment_handler() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    for (parent, possible) in [
        ("outer [Wrap new $p]", true),
        ("if {0} {outer [Wrap new $p]}", false),
        ("outer [error STOP; Wrap new $p]", false),
    ] {
        let source = format!(
            "oo::class create Pin {{method cfg {{}} {{}}}}; oo::class create Wrap {{constructor {{inner}} {{$inner cfg}}}}; proc outer args {{return CUSTOM}}; set p [Pin new]; {parent}"
        );
        let cu = CompilationUnit::build_for_profile(&source, registry.facts(), false, profile);
        let map = object_handle_classes(&cu, registry.facts());
        assert_eq!(
            map.get("inner")
                .is_some_and(|classes| classes.contains("::Pin")),
            possible,
            "{source}: {map:?}",
        );
    }
}

#[test]
fn constructor_param_typed_from_object_arg() {
    crate::install_surfaces();
    // Case B — an object passed *into* a constructor: `Wrap new $p` binds
    // the constructor's parameter `inner` to ::Pin, so `$inner method …`
    // inside the constructor body resolves (VTA constructor-param edge).
    let registry = release_registry();
    let src = "oo::class create Pin { method cfg {args} {} }\n\
                   oo::class create Wrap {\n\
                     variable held\n\
                     constructor {inner} { $inner cfg; set held $inner }\n\
                   }\n\
                   set p [Pin new]\n\
                   set w [Wrap new $p]\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("inner").map(|s| s.contains("::Pin")),
        Some(true),
        "constructor param `inner` should be a ::Pin handle; got {map:?}"
    );
    // …and the aliasing edge carries it onto the instance var it is stored
    // in, so a *different* method dispatching `$held m` resolves too.
    assert_eq!(
        map.get("held").map(|s| s.contains("::Pin")),
        Some(true),
        "instance var `held` should alias the ::Pin ctor param; got {map:?}"
    );
}

#[test]
fn instance_var_from_constructor_param_bridges_methods() {
    crate::install_surfaces();
    // The full Case-B shape: an object flows in through the constructor,
    // is stored in an instance variable, and is dispatched on from an
    // unrelated method.  ctor-param + aliasing edges together resolve it.
    let registry = release_registry();
    let src = "oo::class create Motor { method spin {args} {} }\n\
                   oo::class create Car {\n\
                     variable engine\n\
                     constructor {e} { set engine $e }\n\
                     method go {} { $engine spin }\n\
                   }\n\
                   set m [Motor new]\n\
                   set c [Car new $m]\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_handle_classes(&cu, registry.facts());
    assert_eq!(
        map.get("engine").map(|s| s.contains("::Motor")),
        Some(true),
        "instance var `engine` should be a ::Motor handle via ctor param; got {map:?}"
    );
}

/// A widget factory returns the path it creates: Tk 9.0.3 gives `.tree
/// Treeview` for `set t [ttk::treeview .tree]; list $t [winfo class $t]`.
/// The variable holding the result is a handle of the same class as the
/// path the bare form publishes.
#[test]
fn a_factory_result_held_in_a_variable_is_a_handle_of_the_published_class() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let class_of = |source: &str| {
        let cu = CompilationUnit::build_for(source, registry.facts(), false);
        let mut classes: Vec<_> = object_handle_classes(&cu, registry.facts())
            .into_iter()
            .collect();
        classes.sort_by(|left, right| left.0.cmp(&right.0));
        classes
    };
    let treeview = HashSet::from(["ttk::treeview".to_owned()]);
    assert_eq!(
        class_of("package require Tk\nttk::treeview .tree\n.tree current\n"),
        [(".tree".to_owned(), treeview.clone())]
    );
    assert_eq!(
        class_of("package require Tk\nset t [ttk::treeview .tree]\n$t current\n"),
        [("t".to_owned(), treeview)]
    );
}

#[test]
fn snit_named_constructor_has_nominal_name_without_a_physical_class() {
    crate::install_surfaces();
    let source = "package require snit\nsnit::type foo { method smeth {} {} }\nset o [foo create x]\n$o smeth\n";
    let (registry, cu) = provided_unit(
        source,
        &[crate::unit_support::provider_fixtures::Provider::Snit],
    );
    let facts = object_handle_facts(&cu, registry.facts());
    let read = u32::try_from(source.find("$o smeth").unwrap()).unwrap();
    assert!(facts.classes_in_scope(read, "o").is_none());
    assert!(facts.proven_reads.iter().all(|proof| proof.variable != "o"));
    let create = u32::try_from(source.find("foo create").unwrap()).unwrap();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let entry = crate::unit_support::provider_fixtures::entry(
        &registry,
        &[crate::unit_support::provider_fixtures::Provider::Snit],
    );
    let selected = tcl_binding::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        entry.options(),
    );
    assert!(
        selected
            .invocation_at_source("::foo", create)
            .nominal_definition_name_result(registry.facts())
            .is_some()
    );
    let unprovided = tcl_binding::command_binding::SourceCommandBindings::analyse(
        source,
        config,
        registry.facts(),
    );
    assert!(
        unprovided
            .invocation_at_source("::foo", create)
            .nominal_definition_name_result(registry.facts())
            .is_none()
    );
}

#[test]
fn collection_of_objects_is_tracked() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let src = "oo::class create Pin {}\n\
                   dict set pins a [Pin new]\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_collection_classes(&cu);
    assert_eq!(
        map.get("pins").map(|s| s.contains("::Pin")),
        Some(true),
        "pins should be a collection of ::Pin; got {map:?}"
    );
}

#[test]
fn collection_class_bridges_across_methods() {
    crate::install_surfaces();
    // The interprocedural case: one method fills the `pins`
    // collection, a *different* method dispatches on an element.  The
    // cross-scope union makes `pins` a collection-of-Pin at both sites.
    let registry = CommandRegistry::build_default();
    let src = "oo::class create Pin { method cfg {args} {} }\n\
                   oo::class create Dev {\n\
                     variable pins\n\
                     method add {k} { ::dict set pins $k [::Pin new] }\n\
                     method use {k} { [::dict get $pins $k] cfg -node 1 }\n\
                   }\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_collection_classes(&cu);
    assert_eq!(
        map.get("pins").map(|s| s.contains("::Pin")),
        Some(true),
        "pins should be a collection of ::Pin, harvested from method add; got {map:?}"
    );
}

#[test]
fn spicegentcl_configurable_device_shape_resolves() {
    crate::install_surfaces();
    // The exact SpiceGenTcl shape: namespaced `oo::configurable` classes,
    // the collection built and dispatched in the *same* big method's switch
    // arms with fully-qualified constructors.  Locks in that an
    // `oo::configurable` class body is lowered, so its `[::ns::Pin new]`
    // writes type the `Pins` dict.
    let registry = CommandRegistry::build_default();
    let src = "namespace eval ::SpiceGenTcl {\n\
                     oo::configurable create Pin { property node }\n\
                     oo::configurable create Device {\n\
                       variable Pins\n\
                       method actOnPin {action pin node} {\n\
                         ::switch -- $action {\n\
                           add { ::dict append Pins $pin [::SpiceGenTcl::Pin new $pin $node] }\n\
                           node { [::dict get $Pins $pin] configure -node $node }\n\
                         }\n\
                       }\n\
                     }\n\
                   }\n";
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let map = object_collection_classes(&cu);
    assert_eq!(
        map.get("Pins").map(|s| s.contains("::SpiceGenTcl::Pin")),
        Some(true),
        "Pins should be a collection of ::SpiceGenTcl::Pin; got {map:?}"
    );
}

/// Build a unit and its full fact set in one step (the tests below want
/// both).
/// The shipped catalogue projected for Tcl 8.6, the release these
/// fixtures analyse.
fn release_registry() -> CommandRegistry {
    CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
}

fn facts_for(src: &str) -> (CommandRegistry, ObjectHandleFacts) {
    let registry = release_registry();
    let cu = CompilationUnit::build_for(src, registry.facts(), false);
    let facts = object_handle_facts(&cu, registry.facts());
    (registry, facts)
}

/// The classes `by_scope` binds for `(owner, var)`, sorted for a stable
/// assertion message.
fn scoped(facts: &ObjectHandleFacts, owner: &str, var: &str) -> Vec<String> {
    let owners = facts
        .owner_spans
        .iter()
        .filter_map(|span| {
            if span.unit == owner {
                Some(ObjectFactOwner::Frame(span.frame))
            } else if span.class.as_deref() == Some(owner) {
                span.class_owner.clone()
            } else {
                None
            }
        })
        .collect::<HashSet<_>>();
    let mut values = owners
        .into_iter()
        .flat_map(|owner| {
            facts
                .by_scope
                .get(&(owner, var.to_owned()))
                .into_iter()
                .flatten()
                .cloned()
        })
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

#[test]
fn colliding_method_reports_have_distinct_scoped_object_candidates() {
    crate::install_surfaces();
    let source = "namespace eval A {}\noo::class create A::B {method c {} {set handle [Pin new]}}\noo::class create A {method B::c {} {set handle 0}}\n";
    let registry = release_registry();
    let unit = CompilationUnit::build_for(source, registry.facts(), false);
    let facts = object_handle_facts(&unit, registry.facts());
    let scopes = facts
        .owner_spans
        .iter()
        .filter(|scope| scope.unit == "::A::B::c")
        .collect::<Vec<_>>();
    assert_eq!(scopes.len(), 2);
    assert_ne!(scopes[0].frame, scopes[1].frame);
    assert_ne!(scopes[0].class_owner, scopes[1].class_owner);
}

#[test]
fn any_scope_is_verbatim_object_handle_classes() {
    crate::install_surfaces();
    // The widened carrier must not perturb the map every existing consumer
    // reads: `any_scope` is the old return value, byte-for-byte.
    for src in [
        "set chart [ticklecharts::chart new]\n$chart Xaxis -name x\n",
        "oo::class create Pin { method cfg {args} {} }\n\
             proc connect {dev} { $dev cfg }\n\
             set p [Pin new]\nconnect $p\n",
        "set x [expr {1 + 2}]\n",
        "",
    ] {
        let registry = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(src, registry.facts(), false);
        assert_eq!(
            object_handle_facts(&cu, registry.facts()).any_scope,
            object_handle_classes(&cu, registry.facts()),
            "any_scope must equal object_handle_classes for `{src}`"
        );
    }
}

#[test]
fn empty_seed_fast_path_is_behaviour_preserving() {
    crate::install_surfaces();
    // The fast path skips the propagation walk when no edge can fire.  Pin
    // it against the unconditional walk on every shape that binds
    // from an *empty seed set* — a bare `out.is_empty()` gate (the obvious
    // one) silently drops all four of the middle cases here.
    for src in [
        // Nothing at all: the fast path fires.
        "proc noop {} { return 1 }\nset a 1\nputs $a\n",
        "proc a {x} { b $x }\nproc b {y} { puts $y }\na 1\n",
        // Proc-return edge from a factory whose object never lands in a
        // `set` target the harvest can see.
        "oo::class create Pin { method cfg {args} {} }\n\
             proc make {} { return [Pin new] }\n\
             set c [make]\n$c cfg\n",
        // `arg_classes`' direct-constructor branch: a registry factory
        // written straight into a proc-parameter, a constructor
        // parameter, and a bare naming factory.
        "proc take {dev} { $dev curselection }\ntake [listbox .l]\n",
        "oo::class create Wrap { constructor {inner} { $inner curselection } }\n\
             Wrap new [listbox .l]\n",
        "proc take {dev} { $dev walk root }\ntake [struct::graph]\n",
        // Nested inside an assigned value.
        "oo::class create Wrap { constructor {inner} {} }\n\
             set w [Wrap new [listbox .l]]\n",
    ] {
        let registry = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(src, registry.facts(), false);
        assert_eq!(
            object_handle_classes(&cu, registry.facts()),
            object_handle_classes_full_walk(&cu, registry.facts()),
            "the empty-seed fast path changed the map for `{src}`"
        );
    }
}

#[test]
fn owner_attribution_alias_edge_binds_in_the_assigning_unit() {
    crate::install_surfaces();
    // `set b $a` inside `mk` binds `b` in `::mk`, not globally — the
    // same-name collision across procs `any_scope` cannot avoid.
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             proc mk {} { set a [Pin new]\n set b $a\n $b cfg }\n\
             proc other {} { set b 7\n puts $b }\n",
    );
    assert_eq!(scoped(&facts, "::mk", "b"), vec!["::Pin".to_owned()]);
    assert!(
        scoped(&facts, "::other", "b").is_empty(),
        "`b` in ::other is an unrelated integer; by_scope must not widen \
             onto it (any_scope does: {:?})",
        facts.any_scope.get("b")
    );
}

#[test]
fn generic_factory_return_candidates_flow_without_a_return_type_receipt() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (prefix, expected) in [
        ("oo::class create Pin {}", true),
        (
            "oo::class create Pin {}; rename Pin {}; proc Pin args {return plain}",
            false,
        ),
    ] {
        let source = format!(
            "{prefix}; proc make {{}} {{return [Pin new]}}; proc take {{dev}} {{return ok}}; set receiver [make]; take $receiver"
        );
        let mut unit = CompilationUnit::build_for_profile(
            &source,
            registry.facts(),
            false,
            registry.profile().unwrap(),
        );
        unit.procedures.remove(
            unit.ir_module
                .procedures
                .unique_display("::make")
                .unwrap()
                .0,
        );
        unit.procedures.remove(
            unit.ir_module
                .procedures
                .unique_display("::take")
                .unwrap()
                .0,
        );
        let facts = object_handle_facts(&unit, registry.facts());
        assert_eq!(
            facts
                .any_scope
                .get("dev")
                .is_some_and(|classes| classes.contains("::Pin")),
            expected,
            "the retained factory implementation selects the advisory flow: {facts:?}"
        );
        assert!(
            !facts.returns_object.contains_key(
                unit.ir_module
                    .procedures
                    .unique_display("::make")
                    .unwrap()
                    .0
            )
        );
    }
}

#[test]
fn owner_attribution_return_edge_binds_in_the_assigning_unit() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             proc make {} { set p [Pin new]\n return $p }\n\
             proc use {} { set q [make]\n $q cfg }\n",
        registry.facts(),
        false,
    );
    let facts = object_handle_facts(&unit, registry.facts());
    assert_eq!(scoped(&facts, "::use", "q"), vec!["::Pin".to_owned()]);
    assert_eq!(
        facts
            .returns_object
            .get(
                unit.ir_module
                    .procedures
                    .unique_display("::make")
                    .unwrap()
                    .0
            )
            .map(String::as_str),
        Some("::Pin"),
        "the factory-proc return fact must be exported; got {:?}",
        facts.returns_object
    );
}

#[test]
fn owner_attribution_param_edge_binds_in_the_callee() {
    crate::install_surfaces();
    // `connect $p` binds `dev` in `::connect` — the callee, where the name
    // lives — not in the caller that supplied the argument.
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             proc connect {dev} { $dev cfg }\n\
             set p [Pin new]\nconnect $p\n",
    );
    assert_eq!(scoped(&facts, "::connect", "dev"), vec!["::Pin".to_owned()]);
    assert!(
        scoped(&facts, "::top", "dev").is_empty(),
        "the param edge must not bind `dev` at the call site's scope"
    );
    assert_eq!(scoped(&facts, "::top", "p"), vec!["::Pin".to_owned()]);
}

#[test]
fn owner_attribution_ctor_param_edge_binds_in_the_constructor() {
    crate::install_surfaces();
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             oo::class create Wrap {\n\
               variable held\n\
               constructor {inner} { $inner cfg; set held $inner }\n\
             }\n\
             set p [Pin new]\nset w [Wrap new $p]\n",
    );
    assert_eq!(
        scoped(&facts, "::Wrap::<constructor>", "inner"),
        vec!["::Pin".to_owned()],
        "the ctor param is owned by the constructor unit; by_scope={:?}",
        facts.by_scope
    );
}

#[test]
fn owner_attribution_instance_var_is_owned_by_the_class() {
    crate::install_surfaces();
    // The cross-method bridge: `engine` is written in `Car`'s constructor
    // and read in `Car`'s `go`.  Keying it by the *class* (not by either method)
    // is what makes the cross-method dispatch resolvable at all.
    let (_r, facts) = facts_for(
        "oo::class create Motor { method spin {args} {} }\n\
             oo::class create Car {\n\
               variable engine\n\
               constructor {e} { set engine $e }\n\
               method go {} { $engine spin }\n\
             }\n\
             set m [Motor new]\nset c [Car new $m]\n",
    );
    assert_eq!(
        scoped(&facts, "::Car", "engine"),
        vec!["::Motor".to_owned()],
        "instance var `engine` is owned by ::Car; by_scope={:?}",
        facts.by_scope
    );
    assert!(
        scoped(&facts, "::Car::<constructor>", "engine").is_empty(),
        "an instance variable must not also be keyed by the writing method"
    );
    // …and `classes_in_scope` finds it from a byte inside the *other*
    // method, via the class fallback.
    let offset = facts
        .owner_spans
        .iter()
        .find(|o| o.unit == "::Car::go")
        .expect("::Car::go has an owner span")
        .span
        .start();
    assert_eq!(
        facts
            .classes_in_scope(offset, "engine")
            .map(|s| s.contains("::Motor")),
        Some(true),
        "classes_in_scope inside ::Car::go must reach the class-owned name"
    );
}

#[test]
fn collection_and_global_cell_facts_are_exported() {
    crate::install_surfaces();
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             dict set pins a [Pin new]\n\
             set ::board [listbox .l]\n",
    );
    assert_eq!(
        facts.collections.get("pins").map(|s| s.contains("::Pin")),
        Some(true),
        "collections must carry object_collection_classes verbatim; got {:?}",
        facts.collections
    );
    assert_eq!(
        facts
            .global_object_cells
            .get("::board")
            .map(|s| s.contains("listbox")),
        Some(true),
        "a `::`-qualified handle must be exported as a global cell; got {:?}",
        facts.global_object_cells
    );
    assert!(
        !facts.global_object_cells.contains_key("pins"),
        "an unqualified local is not a global cell"
    );
}

#[test]
fn registry_factory_operator_form_binds_nothing_by_scope() {
    crate::install_surfaces();
    // The `by_scope` twin of `registry_factory_operator_form_binds_nothing`:
    // the deserialise operator words name no object command, so the
    // abstention must survive in the scope-keyed map too — a bogus `=`
    // binding there would be read by the rename/refusal consumers.
    let registry = CommandRegistry::build_default();
    for op in ["=", ":=", "as", "deserialize"] {
        let src = format!("struct::graph {op} $serial\n");
        let cu = CompilationUnit::build_for(&src, registry.facts(), false);
        let facts = object_handle_facts(&cu, registry.facts());
        assert!(
            !facts.any_scope.contains_key(op),
            "`struct::graph {op}` must not track `{op}` in any_scope"
        );
        assert!(
            facts.by_scope.keys().all(|(_owner, name)| name != op),
            "`struct::graph {op}` must not track `{op}` in by_scope; got {:?}",
            facts.by_scope
        );
    }
}

#[test]
fn by_scope_does_not_import_another_units_binding_through_an_alias() {
    crate::install_surfaces();
    // FP guard.  `x` is a `::Pin` in `::a` and a plain integer in `::b`.
    // `any_scope` unions the two — that is its documented, deliberate
    // imprecision — but the alias `set y $x` inside `::b` must resolve `x`
    // **in `::b`**, where there is no object.  A `(::b, y) → ::Pin` entry
    // would be a false *singleton* in the map the rename edits and the
    // "provably a different class" refusal gate read as authoritative: it
    // would rewrite an unrelated integer.
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             proc a {} { set x [Pin new] }\n\
             proc b {} { set x 0\n set y $x }\n",
    );
    assert_eq!(
        scoped(&facts, "::a", "x"),
        vec!["::Pin".to_owned()],
        "the seed itself must still be scope-keyed to ::a"
    );
    assert!(
        scoped(&facts, "::b", "y").is_empty(),
        "`y` in ::b aliases ::b's own integer `x`, not ::a's Pin; \
             by_scope must not import the other unit's binding (any_scope \
             legitimately unions it: {:?})",
        facts.any_scope.get("y")
    );
    assert!(
        scoped(&facts, "::b", "x").is_empty(),
        "::b's `x` is an integer; by_scope must not bind it"
    );
}

#[test]
fn by_scope_alias_within_one_unit_still_propagates() {
    crate::install_surfaces();
    // TP twin of the guard above: the same alias edge, both ends in the
    // same unit, must still bind.
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             proc c {} { set p [Pin new]\n set q $p\n $q cfg }\n",
    );
    assert_eq!(
        scoped(&facts, "::c", "q"),
        vec!["::Pin".to_owned()],
        "an alias whose source is bound in the *same* unit must propagate; \
             by_scope={:?}",
        facts.by_scope
    );
}

#[test]
fn by_scope_instance_var_alias_reads_the_class_owner() {
    crate::install_surfaces();
    // The cross-method bridge under scoped propagation: `engine` is
    // written in the constructor and read in another method.  The source lookup for
    // `set m $engine` inside `::Car::go` must fall back to the *class*
    // owner, or the bridge the design is built on would break.
    let (_r, facts) = facts_for(
        "oo::class create Motor { method spin {args} {} }\n\
             oo::class create Car {\n\
               variable engine\n\
               constructor {e} { set engine $e }\n\
               method go {} { set m $engine\n $m spin }\n\
             }\n\
             set mo [Motor new]\n\
             set c [Car new $mo]\n",
    );
    assert_eq!(
        scoped(&facts, "::Car", "engine"),
        vec!["::Motor".to_owned()],
        "the class-owned instance variable must still bind"
    );
    assert_eq!(
        scoped(&facts, "::Car::go", "m"),
        vec!["::Motor".to_owned()],
        "reading a class-owned instance variable from a method must resolve \
             through the class owner; by_scope={:?}",
        facts.by_scope
    );
}

#[test]
fn by_scope_cross_unit_call_edges_still_bind() {
    crate::install_surfaces();
    // The two legitimately cross-scope edges must survive the scoped
    // source resolution: a proc-return edge (the source is the callee's
    // return type, which is unit-independent) and a proc-parameter edge
    // (the argument is resolved in the *caller*, bound in the callee).
    let (_r, facts) = facts_for(
        "oo::class create Pin { method cfg {args} {} }\n\
             proc make {} { set p [Pin new]\n return $p }\n\
             proc connect {dev} { $dev cfg }\n\
             proc drive {} { set q [make]\n connect $q }\n",
    );
    assert_eq!(
        scoped(&facts, "::drive", "q"),
        vec!["::Pin".to_owned()],
        "the proc-return edge binds in the assigning unit; by_scope={:?}",
        facts.by_scope
    );
    assert_eq!(
        scoped(&facts, "::connect", "dev"),
        vec!["::Pin".to_owned()],
        "the proc-parameter edge reads the argument in ::drive and binds \
             the parameter in ::connect; by_scope={:?}",
        facts.by_scope
    );
}

#[test]
fn method_return_capture_types_the_handle() {
    crate::install_surfaces();
    // `set b [$a make]` — the receiver is already typed and
    // `::A::make`'s own return type names an object class, so the captured
    // handle is a ::B in both facts.
    let (_r, facts) = facts_for(
        "oo::class create A { method make {} { ::return [::B new] } }\n\
             oo::class create B { method greet {} { ::return \"hi\" } }\n\
             set a [A new]\n\
             set b [$a make]\n\
             $b greet\n",
    );
    assert_eq!(
        facts.any_scope.get("b").map(|s| s.contains("::B")),
        Some(true),
        "`b` should be a ::B handle via the method-return edge; got {:?}",
        facts.any_scope
    );
    assert_eq!(
        scoped(&facts, "::top", "b"),
        vec!["::B".to_owned()],
        "the method-return edge binds in the assigning unit; by_scope={:?}",
        facts.by_scope
    );
}

#[test]
fn method_return_edge_abstains_on_computed_member_and_literal_return() {
    crate::install_surfaces();
    // TN twins of the edge: a computed member word proves nothing, and a
    // method returning a plain literal types no handle.
    let (_r, facts) = facts_for(
        "oo::class create A {\n\
               method make {} { return [B new] }\n\
               method name {} { return plain }\n\
             }\n\
             oo::class create B {}\n\
             set a [A new]\n\
             set m make\n\
             set b [$a $m]\n\
             set c [$a name]\n",
    );
    assert!(
        !facts.any_scope.contains_key("b"),
        "a computed member word must not bind; got {:?}",
        facts.any_scope
    );
    assert!(
        !facts.any_scope.contains_key("c"),
        "a literal-returning method must not bind; got {:?}",
        facts.any_scope
    );
}

#[test]
fn method_return_edge_does_not_import_another_units_receiver() {
    crate::install_surfaces();
    // The by_scope guard for the new edge: `a` is a ::A only inside
    // `::mk`; a same-named `a` in `::other` is untyped there, so the
    // capture in `::other` must not bind in the scope-keyed map (the
    // union may — its documented imprecision).
    let (_r, facts) = facts_for(
        "oo::class create A { method make {} { ::return [::B new] } }\n\
             oo::class create B {}\n\
             proc mk {} { set a [A new]\n set b [$a make] }\n\
             proc other {} { set a 1\n set b [$a make] }\n",
    );
    assert_eq!(
        scoped(&facts, "::mk", "b"),
        vec!["::B".to_owned()],
        "the in-unit capture must bind; by_scope={:?}",
        facts.by_scope
    );
    assert!(
        scoped(&facts, "::other", "b").is_empty(),
        "::other's `a` is an integer; the scoped fact must not import \
             ::mk's receiver; by_scope={:?}",
        facts.by_scope
    );
}

#[test]
fn owner_spans_are_sorted_and_resolve_the_innermost_scope() {
    crate::install_surfaces();
    let (_r, facts) = facts_for(
        "set g 1\n\
             proc alpha {} { set a 1 }\n\
             oo::class create K { method m {} { set b 2 } }\n\
             proc beta {} { set c 3 }\n",
    );
    assert!(
        facts
            .owner_spans
            .windows(2)
            .all(|w| w[0].span.start() <= w[1].span.start()),
        "owner_spans must be start-sorted for binary search; got {:?}",
        facts.owner_spans
    );
    // Top-level bytes resolve to `::top`, so a top-level handle has an
    // owner to key against rather than falling off the index.
    assert_eq!(
        facts.owner_at(0).map(|o| o.unit.as_str()),
        Some("::top"),
        "byte 0 is top-level code; got {:?}",
        facts.owner_at(0)
    );
    for unit in ["::alpha", "::beta", "::K::m"] {
        let span = facts
            .owner_spans
            .iter()
            .find(|o| o.unit == unit)
            .unwrap_or_else(|| panic!("{unit} must have an owner span"))
            .span;
        assert_eq!(
            facts.owner_at(span.start()).map(|o| o.unit.as_str()),
            Some(unit),
            "owner_at must resolve a byte inside {unit} to it, not to the \
                 enclosing top level; owner_spans={:?}",
            facts.owner_spans
        );
    }
    assert_eq!(
        facts
            .owner_spans
            .iter()
            .find(|o| o.unit == "::K::m")
            .and_then(|o| o.class.as_deref()),
        Some("::K"),
        "a method's owner span must name its class for the fallback key"
    );
}
