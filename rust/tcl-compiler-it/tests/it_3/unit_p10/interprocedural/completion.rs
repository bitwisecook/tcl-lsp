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

//! Moved from `tcl-compiler/src/interprocedural/completion.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap; // p10-parent-use
// p10-parent-use
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_registry::CommandRegistry; // p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use

const DIALECT: &str = "tcl8.6";
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

pub(crate) fn logical_unit(
    source: &str,
    dialect: &str,
) -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    CompilationUnit,
) {
    // Explicit conditional source model; this fixture grants no native
    // worker, actual entry, normal completion or executable replacement.
    let environment = tcl_registry::model::ingress::resolve_environment(dialect);
    let selected = environment.analyser_profile();
    let mut profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-procedure-completion-control",
        &[],
        "Logical procedure completion control",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    );
    profile.runtime_base = selected.runtime_base;
    profile.grammar = selected.grammar;
    let profile = profile.intern();
    let context = environment.default_context_registry();
    let registry = context.commands();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    assert!(input.has_logical_source_name_context());
    let declared = tcl_compiler::analyser::utils::document_declared_surface(source, None, dialect);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        logical_source_input: Some(input.clone()),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_source_entry(
        source,
        UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: Some(&declared),
        },
        &entry,
    );
    (context, unit)
}

/// Conditional summaries under the actual source and selected grammar.
fn summaries(
    source: &str,
    dialect: &str,
) -> HashMap<
    tcl_compiler::command_binding::ir::ProcedureId,
    tcl_compiler::interprocedural::ProcSummary,
> {
    let (context, unit) = logical_unit(source, dialect);
    let profile = unit.ir_module.dialect_profile;
    unit.with_interprocedural(context.commands().facts(), profile)
        .interproc
        .expect("the summaries")
        .procedures
}

/// Whether each procedure of `source` completes, by its summary.
fn completes(source: &str) -> HashMap<String, bool> {
    completes_under(source, DIALECT)
}

/// Whether each procedure of `source` completes under `dialect`.
fn completes_under(source: &str, dialect: &str) -> HashMap<String, bool> {
    summaries(source, dialect)
        .into_iter()
        .fold(HashMap::new(), |mut shown, (_, summary)| {
            assert!(
                shown
                    .insert(summary.qualified_name, summary.completes)
                    .is_none(),
                "authored completion fixture labels must be unique"
            );
            shown
        })
}

/// Whether `procedure` is surely defined where `runner`'s calls run.
fn defined_for(source: &str, runner: &str, procedure: &str) -> bool {
    let summaries = summaries(source, DIALECT);
    let caller = fixture_id(&summaries, runner);
    let target = fixture_id_if_present(&summaries, procedure);
    summaries[&caller]
        .defined_callees
        .iter()
        .any(|id| Some(*id) == target)
}

/// A procedure called before the `proc` statement that defines it has
/// run raises `invalid command name`, so a callee counts as defined only
/// where a direct top-level `proc` statement defines it before the load
/// may first run the caller: the load runs `main` (as a statement,
/// in a substitution, under `catch`, through `eval` or from a `namespace
/// eval`) before `label`'s definition, or `label` is defined only under
/// a condition, and `label` is not defined for `main`. Defined first, or
/// with `main` run only by a callback, after the load, it is; so is a
/// `namespace eval` body's direct definition, and the completion of a
/// caller follows its callees' definitions.
#[test]
fn a_callee_counts_as_defined_only_where_its_definition_surely_ran() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Conditional Logical model only; no Native invocation is asserted.
    let main = "proc main {} {set a [label abc]; return 1}\n";
    let label = "proc label {x} {return [string length $x]}\n";
    for run in [
        "main\n",
        "puts [main]\n",
        "puts [catch main]\n",
        "set s main\neval $s\n",
        "namespace eval ns {::main}\n",
        "puts [catch {time main}]\n",
    ] {
        let source = format!("{main}{run}{label}");
        assert!(
            !defined_for(&source, "::main", "::label"),
            "{source:?}: `main` runs before `label` is defined"
        );
    }
    let conditional = format!("if {{[info exists ::env(NOPE)]}} {{\n{label}}}\n{main}");
    assert!(!defined_for(&conditional, "::main", "::label"));
    let nested = format!("proc outer {{}} {{\n{label}}}\n{main}");
    assert!(!defined_for(&nested, "::main", "::label"));
    for source in [
        format!("{label}{main}main\n"),
        format!("{main}{label}"),
        format!("{main}{label}after 0 main\n"),
        format!("{main}namespace eval ns {{\n    {label}}}\n"),
    ] {
        let callee = if source.contains("namespace eval") {
            "::ns::label"
        } else {
            "::label"
        };
        let source = source.replace("[label abc]", &format!("[{callee} abc]"));
        assert!(
            defined_for(&source, "::main", callee),
            "{source:?}: `{callee}` is defined before `main` can run"
        );
    }
    let chained = format!(
        "proc wraps {{}} {{return [label abc]}}\nproc main {{}} {{return [wraps]}}\nmain\n{label}"
    );
    let completes = completes(&chained);
    assert!(completes["::label"], "`label` itself completes");
    assert!(
        !completes["::wraps"] && !completes["::main"],
        "`wraps` runs before `label` is defined: {completes:?}"
    );
}

/// A word the release's parser rejects is a compile error when the body
/// is first compiled, so a body holding one never completes:
/// content welded to a closing quote or brace under every release, and
/// `{*}` under 8.4, which reads it as a braced word.
#[test]
fn a_word_the_release_rejects_never_completes() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Conditional Logical model only; no Native invocation is asserted.
    for (body, dialects) in [
        (
            "return [string length \"a\"b]",
            &["tcl8.4", "tcl8.6", "tcl9.0"][..],
        ),
        (
            "return [string length {a}b]",
            &["tcl8.4", "tcl8.6", "tcl9.0"][..],
        ),
        ("string length {a}$x", &["tcl8.4", "tcl8.6", "tcl9.0"][..]),
        ("return [string length {*}$x]", &["tcl8.4"][..]),
    ] {
        let source = format!("proc lbl {{x}} {{{body}}}\n");
        for dialect in dialects {
            assert!(
                !completes_under(&source, dialect)["::lbl"],
                "{dialect}: {body:?} is a compile error"
            );
        }
    }
    let clean = "proc lbl {x} {return [string length \"a\"]}\n";
    assert!(completes_under(clean, "tcl8.4")["::lbl"]);
}

/// A straight-line body whose every command completes whatever its words
/// hold completes, through the calls it makes to procedures that do: a
/// literal return, an empty body, `string length` of a parameter or of a
/// scalar the body set, and a call with the word count the callee takes.
#[test]
fn a_body_of_commands_that_complete_completes() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Conditional Logical model only; no Native invocation is asserted.
    let completes = completes(
        "proc one {} {return 1}\n\
         proc empty {} {}\n\
         proc len {x} {return [string length $x]}\n\
         proc twice {x} {set n [string length $x]; set m $n; return $m$n}\n\
         proc wraps {y} {return [len $y]}\n\
         proc runs {y} {len $y}\n\
         proc chain {} {return [wraps [one]]}\n",
    );
    for name in [
        "::one", "::empty", "::len", "::twice", "::wraps", "::runs", "::chain",
    ] {
        assert!(completes[name], "{name} completes");
    }
}

/// A body that may raise does not complete: an expression, an `incr`, a
/// registry command that states an error among its completions, a read of
/// a variable the body never set, an element or a qualified store, an
/// expansion, control flow, a link, a call whose word count the callee
/// rejects, a callee that may raise, and a recursion, direct or mutual,
/// which the nesting limit ends.
#[test]
fn a_body_that_may_raise_does_not_complete() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Conditional Logical model only; no Native invocation is asserted.
    let completes = completes(
        "proc add {a b} {expr {$a + $b}}\n\
         proc sum {a} {return [expr {$a + 1}]}\n\
         proc bump {x} {incr x; return $x}\n\
         proc first {x} {return [lindex $x 0]}\n\
         proc unread {} {return $y}\n\
         proc element {} {set a(k) 1; return 1}\n\
         proc qualified {} {set ::g 1; return 1}\n\
         proc expand {l} {return [string length {*}$l]}\n\
         proc branch {x} {if {$x} {return 1}; return 0}\n\
         proc link {name} {upvar 1 $name v; return $v}\n\
         proc len {x} {return [string length $x]}\n\
         proc short {} {return [len]}\n\
         proc long {} {return [len a b]}\n\
         proc wraps {} {return [add 1 2]}\n\
         proc rec {n} {return [string length [rec $n]]}\n\
         proc ping {n} {return [pong $n]}\n\
         proc pong {n} {return [ping $n]}\n",
    );
    for name in [
        "::add",
        "::sum",
        "::bump",
        "::first",
        "::unread",
        "::element",
        "::qualified",
        "::expand",
        "::branch",
        "::link",
        "::short",
        "::long",
        "::wraps",
        "::rec",
        "::ping",
        "::pong",
    ] {
        assert!(!completes[name], "{name} may raise");
    }
    assert!(completes["::len"], "the callee itself completes");
}

/// A registry command's completion is the builtin's: a procedure of the
/// module that takes its name answers for it, a `rename` leaves the name
/// to another command, and a document's own declaration answers alone and
/// states no completion — a stub's `-pure` says the command changes
/// nothing, not that it completes.
#[test]
fn a_rebound_or_declared_head_states_no_completion() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Conditional Logical model only; no Native invocation is asserted.
    let shadowed =
        completes("proc string {args} {error boom}\nproc len {x} {return [string length $x]}\n");
    assert!(
        !shadowed["::len"],
        "`string` is the module's procedure, which raises"
    );
    let renamed = completes("rename string _string\nproc len {x} {return [string length $x]}\n");
    assert!(!renamed["::len"], "`string` no longer names the builtin");
    let stub = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub mylen {x} -pure\n# tcl-lsp: stubs-end\n\
                proc len {x} {return [mylen $x]}\n";
    assert!(
        !completes(stub)["::len"],
        "a stub states purity, not completion"
    );
    let redeclared = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub string {args} -pure\n\
                      # tcl-lsp: stubs-end\nproc len {x} {return [string length $x]}\n";
    assert!(
        !completes(redeclared)["::len"],
        "the document's declaration of `string` answers alone"
    );
}

/// The summary built from the IR alone holds no command trust, so it
/// states no completion.
#[test]
fn the_ir_only_summary_states_no_completion() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Conditional Logical model only; no Native invocation is asserted.
    let profile = tcl_registry::model::ingress::resolve_environment(DIALECT).analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for(DIALECT).commands();
    let ir = tcl_compiler::lowering::lower_to_ir("proc one {} {return 1}\n", registry.facts());
    let summaries = tcl_compiler::interprocedural::build_interprocedural_analysis(
        &ir,
        registry.facts(),
        Some(profile),
        tcl_compiler::interprocedural::ObjectTypeMap::none(),
        tcl_compiler::realm::CommandBindingRealm::none(),
        None,
    );
    assert!(!summaries.procedures[&fixture_id(&summaries.procedures, "::one")].completes);
    assert!(completes("proc one {} {return 1}\n")["::one"]);
}
#[test]
fn original_completion_keeps_alias_prefixes_defaults_and_child_horizons() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Source-model completion, independent of Native entry and edit licence.
    for source in [
        "proc leaf {{x VALUE}} {return $x}; proc p {} {return [leaf]}",
        "proc leaf {x y} {return $y}; interp alias {} fixed {} leaf FIRST; proc p {x} {return [fixed $x]}",
        "proc leaf {x} {return $x}; rename leaf moved; proc p {x} {return [moved $x]}",
        "interp alias {} length_of {} string length; proc p {x} {return [length_of $x]}",
        "proc leaf {x} {return $x}; proc p {} {return [leaf [string length VALUE]]}",
    ] {
        assert!(completes(source)["::p"], "{source}");
    }
    for source in [
        "proc leaf {x y} {return $y}; interp alias {} fixed {} leaf FIRST; proc p {} {return [fixed]}",
        "proc leaf {} {return OK}; proc other {} {error STOP}; interp alias {} called {} other; proc p {} {return [called]}",
        "proc leaf {x} {return $x}; proc p {} {return [leaf [error STOP]]}",
        "proc p {x} {return [string length $x]}; proc string args {error STOP}",
        "proc p {x} {return [unknown_worker $x]}",
    ] {
        assert!(!completes(source)["::p"], "{source}");
    }
}

#[test]
fn original_completion_keeps_selected_scalar_reference_and_element_obligations() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    for source in [
        "proc p {café} {return ${café}}",
        "proc p {{scalar(open}} {return ${scalar(open}}",
        "proc p {{scalar(k)tail}} {return ${scalar(k)tail}}",
        "proc p {{$literal}} {return ${$literal}}",
        "proc p {} {set {scalar(open} VALUE; return ${scalar(open}}",
    ] {
        assert!(completes(source)["::p"], "{source}");
    }
    for source in [
        "proc p {a} {return $a(k)}",
        "proc p {a} {return ${a(k)}}",
        "proc p {a i} {return $a($i)}",
        "proc p {} {return ${café}}",
    ] {
        assert!(!completes(source)["::p"], "{source}");
    }
}

#[test]
fn original_completion_retains_selected_jim_formal_binding_strategy() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    // Actual selected Jim syntax in an explicit Logical source model,
    // independently of native Jim activation and public normal completion.
    for (source, minimum, maximum, names) in [
        (
            "proc p {{x DEFAULT} y} {return $y}",
            1,
            Some(2),
            vec!["x", "y"],
        ),
        ("proc p {args y} {return $y}", 1, None, vec!["args", "y"]),
        (
            "proc p {{args tail} y} {return $tail}",
            1,
            None,
            vec!["tail", "y"],
        ),
    ] {
        let (context, unit) = logical_unit(source, "jim");
        let module = &unit.ir_module;
        assert_eq!(
            module.parameter_grammar(),
            Some(tcl_dialect::ParameterGrammar::Jim)
        );
        let procedure = module
            .procedures
            .get(&fixture_id(&module.procedures, "::p"))
            .unwrap();
        let shape = tcl_compiler::registry_invocation::original_procedure_formal_count_shape(
            module,
            procedure,
            context.commands().facts(),
        )
        .unwrap();
        assert_eq!((shape.minimum, shape.maximum), (minimum, maximum));
        let actual = tcl_compiler::registry_invocation::original_procedure_scalar_bindings(
            module,
            procedure,
            context.commands().facts(),
        )
        .unwrap();
        assert_eq!(actual, names.into_iter().map(str::to_owned).collect());
    }
    for source in [
        "proc p {&x} {return $x}",
        "proc p {{&x DEFAULT}} {return $x}",
        "proc p {{a(k)}} {return $a(k)}",
    ] {
        let (context, unit) = logical_unit(source, "jim");
        let p_id = fixture_id(&unit.ir_module.procedures, "::p");
        let procedure = unit.ir_module.procedures.get(&p_id).unwrap();
        assert!(
            tcl_compiler::registry_invocation::original_procedure_scalar_bindings(
                &unit.ir_module,
                procedure,
                context.commands().facts(),
            )
            .is_none()
        );
        let _ = p_id;
        assert!(!completes_under(source, "jim")["::p"], "{source}");
    }
}

/// Whether `::p`'s summary completes once `change` has edited the lowered
/// module, with the summaries built through the public
/// `CompilationUnit::with_interprocedural` under `registry`.
fn p_completes_after(
    source: &str,
    change: impl FnOnce(&mut tcl_compiler::command_binding::ir::Module),
    registry: Option<&CommandRegistry>,
) -> bool {
    let (context, mut unit) = logical_unit(source, DIALECT);
    let p_id = fixture_id(&unit.ir_module.procedures, "::p");
    change(&mut unit.ir_module);
    let profile = unit.ir_module.dialect_profile;
    unit.with_interprocedural(registry.unwrap_or(context.commands()).facts(), profile)
        .interproc
        .expect("the summaries")
        .procedures[&p_id]
        .completes
}

/// Rewritten (item 264a): completion is read from the public summaries
/// (`with_interprocedural`) in place of the private `procedures_complete`.
/// The foreign-module key mutations need the private
/// `ModuleProcedures::insert` and are dropped.
#[test]
fn original_completion_declines_missing_foreign_native_and_mutated_headers() {
    crate::install_surfaces();
    // naming.interprocedural.original-procedure-completion-source-context
    // docs/design/analysis/name-resolution-proofs/interprocedural-original-procedure-completion-source-context.md
    let source = "proc leaf {x} {return $x}; proc p {x} {return [leaf $x]}";
    assert!(p_completes_after(source, |_| {}, None));
    for (index, change) in original_completion_header_mutations().iter().enumerate() {
        assert!(
            !p_completes_after(source, change, None),
            "header mutation {index}"
        );
    }
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    assert!(!p_completes_after(source, |_| {}, Some(foreign.commands())));
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let context =
            tcl_registry::model::ingress::resolve_environment(dialect).default_context_registry();
        let profile = context.commands().profile().unwrap();
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::clone(&context),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let unit = CompilationUnit::build_with_analysis_input(
            source,
            UnitBuildOptions {
                registry: context.commands().facts(),
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        );
        let unit_profile = unit.ir_module.dialect_profile;
        assert!(
            unit.with_interprocedural(context.commands().facts(), unit_profile)
                .interproc
                .expect("the summaries")
                .procedures
                .values()
                .all(|summary| !summary.completes),
            "{dialect}: no Native entry/activation receipt"
        );
    }
}

/// The header edits each of which must withdraw `::p`'s completion. (The
/// `src` list began with a foreign-module key swap, which needs the private
/// `ModuleProcedures::insert`.)
fn original_completion_header_mutations()
-> &'static [fn(&mut tcl_compiler::command_binding::ir::Module)] {
    &[
        |module| module.source_metadata_input = None,
        |module| module.lexer_config.strict_quoting = !module.lexer_config.strict_quoting,
        |module| module.source = tcl_lexer::SourceImage::document("return OTHER"),
        |module| {
            let id = fixture_id(&module.procedures, "::leaf");
            module.procedures.get_mut(&id).unwrap().qualified_name = "::other".into();
        },
        |module| {
            let id = fixture_id(&module.procedures, "::leaf");
            module.procedures.get_mut(&id).unwrap().params_raw = "{x DEFAULT}".into();
        },
        |module| {
            let id = fixture_id(&module.procedures, "::leaf");
            module.procedures.get_mut(&id).unwrap().params = vec!["y".into()];
        },
        |module| {
            let id = fixture_id(&module.procedures, "::leaf");
            module.procedures.get_mut(&id).unwrap().body_offset += 1;
        },
        |module| {
            let id = fixture_id(&module.procedures, "::leaf");
            module.procedures.get_mut(&id).unwrap().body_source = Some("return OTHER".into());
        },
        |module| {
            let id = fixture_id(&module.procedures, "::leaf");
            module
                .procedures
                .get_mut(&id)
                .unwrap()
                .body
                .statements
                .clear();
        },
    ]
}
