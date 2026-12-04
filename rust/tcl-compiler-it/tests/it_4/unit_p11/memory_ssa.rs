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
use std::collections::HashMap;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::place_bridge::is_clobber;
use tcl_lowering::memory_ssa::*;
use tcl_lowering::ssa::SsaFunction;
use tcl_registry::CommandRegistry;
use tcl_registry::model::semantic::SemanticContext;

#[test]
fn opaque_native_call_retains_unknown_accesses_without_invented_named_definitions() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let native = tcl_binding::command_binding::ir::native_call_for_test(b"opaque \xff");
    assert!(native.has_opaque_native_accesses());
    assert!(is_clobber(&native, registry.facts(), Some(test_context())));
    assert!(statement_has_wildcard_aliasing(
        &native,
        registry.facts(),
        Some(test_context())
    ));
    assert_eq!(
        tcl_lowering::ssa::defs_of_with_registry(&native, Some(registry.facts())),
        [] as [std::string::String; 0]
    );
    let mut scanner = tcl_binding::var_refs::VarReferenceScanner::new(
        tcl_binding::var_refs::VarScanOptions::default(),
    );
    assert_eq!(
        tcl_lowering::ssa::uses_of(&native, &mut scanner, registry.facts()),
        [] as [std::string::String; 0]
    );
    assert!(native.source_edit_span().is_none());
    assert!(tcl_compiler::gvn::statement_writes_state(
        registry.facts(),
        &native,
        registry.profile()
    ));

    let mut context = tcl_binding::var_resolve::ResolveContext::for_function("::f");
    assert_eq!(
        tcl_binding::place_bridge::read_places(&native, &context, registry.facts()),
        [tcl_names::place::unknown_top()]
    );
    assert_eq!(
        tcl_binding::place_bridge::statement_mutation_places(&native, &context, registry.facts()),
        [tcl_names::place::unknown_top()]
    );
    assert!(!context.dynamic_bindings);
    tcl_binding::variable_bindings::transfer_statement(&mut context, &native, registry.facts());
    assert!(context.dynamic_bindings);
    let ssa = make_ssa_with_entry_stmts(vec![native.clone()]);
    let memory = build_memory_ssa(&ssa, registry.facts(), Some(test_context()));
    assert!(memory.has_wildcard_aliasing);
    assert_eq!(memory.count_clobbers, 1);
    assert_eq!(memory.count_defs, 0);
    let script = tcl_binding::command_binding::ir::Script {
        statements: vec![native],
        ..tcl_binding::command_binding::ir::Script::default()
    };
    assert!(matches!(
        tcl_analysis::executable_ir::build_linear_executable_ir(
            registry.facts(),
            Some(test_context()),
            tcl_analysis::executable_ir::ExecutableFunctionId::new(0),
            &script,
        ),
        Err(
            tcl_analysis::executable_ir::SourceCompatibilityDecline::MissingCommandTokens {
                statement_index: 0
            }
        )
    ));
}

fn test_context() -> SemanticContext {
    SemanticContext::for_environment("tcl8.6")
}

fn literal_tokens(
    command: &str,
    args: &[String],
) -> tcl_binding::command_binding::ir::CommandTokens {
    let words: Vec<String> = std::iter::once(command.to_owned())
        .chain(args.iter().cloned())
        .collect();
    let span = tcl_lexer::Span::new(0, 0);
    tcl_binding::command_binding::ir::CommandTokens {
        argv: vec![span; words.len()],
        argv_texts: words.clone(),
        word_exprs: words
            .into_iter()
            .map(|text| tcl_source::words::WordExpr::Literal {
                text,
                source: tcl_source::words::SourceSite::source(span),
            })
            .collect(),
        argv_kinds: vec![tcl_lexer::TokenType::Esc; args.len().saturating_add(1)],
        single_token_word: vec![true; args.len().saturating_add(1)],
        all_tokens: vec![span; args.len().saturating_add(1)],
        expand_word: None,
        synthetic: None,
        facts: tcl_binding::command_binding::ir_facts::InvocationBinding::default(),
        source_bpf_command: None,
    }
}

fn call(cmd: &str, args: &[&str]) -> Statement {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    Statement::Call {
        span: tcl_lexer::Span::new(0, 0),
        command: cmd.into(),
        canonical_command: None,
        tokens: Some(literal_tokens(cmd, &args)),
        args,
        defs: Vec::new(),
        reads: Vec::new(),
        reads_own_defs: false,
        safe_on_uninit: false,
        foreach_groups: None,
    }
}

fn barrier(cmd: &str, args: &[&str]) -> Statement {
    Statement::Barrier {
        span: tcl_lexer::Span::new(0, 0),
        reason: "test".into(),
        command: cmd.into(),
        canonical_command: None,
        args: args.iter().map(|s| (*s).into()).collect(),
        tokens: None,
    }
}

#[test]
fn is_clobber_barrier_and_eval() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert!(is_clobber(
        &barrier("eval", &["x"]),
        reg.facts(),
        Some(test_context())
    ));
    assert!(is_clobber(
        &call("eval", &["script"]),
        reg.facts(),
        Some(test_context())
    ));
    assert!(is_clobber(
        &call("uplevel", &["1", "script"]),
        reg.facts(),
        Some(test_context())
    ));
    assert!(!is_clobber(
        &call("set", &["x", "1"]),
        reg.facts(),
        Some(test_context())
    ));
}

/// A code-evaluating subcommand must be classified as a clobber. Matching
/// a compound spelling such as `"interp eval"` against a bare `command`
/// field never fires; the registry path instead resolves the subcommand
/// word (unique prefixes included) and reads its traits.
#[test]
fn is_clobber_resolves_code_evaluating_subcommands() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert!(is_clobber(
        &call("interp", &["eval", "{}", "script"]),
        reg.facts(),
        Some(test_context())
    ));
    assert!(is_clobber(
        &call("namespace", &["eval", "ns", "script"]),
        reg.facts(),
        Some(test_context())
    ));
    let native_registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let native = tcl_lowering::lowering::lower_to_ir("namespace current", native_registry.facts());
    assert!(!is_clobber(
        &native.top_level.statements[0],
        native_registry.facts(),
        Some(test_context())
    ));
    // The ensemble worker is an independent dependency, absent from a
    // manually constructed public-head-only invocation.
    assert!(is_clobber(
        &call("namespace", &["current"]),
        reg.facts(),
        Some(test_context())
    ));
    assert!(!is_clobber(
        &call("interp", &["exists", "x"]),
        reg.facts(),
        Some(test_context())
    ));

    let mut computed_subcommand = call("namespace", &["current"]);
    let Statement::Call {
        tokens: Some(tokens),
        ..
    } = &mut computed_subcommand
    else {
        panic!("test call has structured tokens");
    };
    tokens.word_exprs[1] = tcl_source::words::WordExpr::Variable {
        spelling: "$operation".to_owned(),
        source: tcl_source::words::SourceSite::source(tcl_lexer::Span::new(0, 0)),
    };
    assert!(is_clobber(
        &computed_subcommand,
        reg.facts(),
        Some(test_context())
    ));
}
use tcl_binding::command_binding::ir::Statement;
use tcl_lowering::ssa::SsaBlock;
use tcl_lowering::ssa::SsaStatement;

fn make_ssa_with_entry_stmts(stmts: Vec<Statement>) -> SsaFunction {
    let mut ssa_stmts: Vec<SsaStatement> = Vec::new();
    for s in stmts {
        ssa_stmts.push(SsaStatement {
            statement: s,
            uses: HashMap::new(),
            defs: HashMap::new(),
            may_defs: std::collections::HashSet::new(),
            destruction_defs: std::collections::HashSet::new(),
            quoted_uses: std::collections::HashSet::new(),
            name_only_uses: std::collections::HashSet::new(),
        });
    }
    let entry = BlockId(0);
    let mut ssa = SsaFunction::trivial("::test", entry, vec!["entry".into()]);
    ssa.blocks.insert(
        entry,
        SsaBlock {
            name: "entry".into(),
            phis: Vec::new(),
            statements: ssa_stmts,
            entry_versions: HashMap::new(),
            exit_versions: HashMap::new(),
        },
    );
    ssa.dominator_tree.insert(entry, Vec::new());
    ssa
}

#[test]
fn compute_aliases_finds_upvar_set() {
    crate::install_surfaces();
    let ssa = make_ssa_with_entry_stmts(vec![call("upvar", &["1", "caller_x", "local_x"])]);
    let sets = compute_aliases(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(sets.len(), 1);
    let set = &sets[0];
    assert!(set.contains_name("caller_x"));
    assert!(set.contains_name("local_x"));
    assert!(set.reason.contains("caller-frame"));
}

#[test]
fn compute_aliases_merges_shared_caller_upvars() {
    crate::install_surfaces();
    // `upvar 1 x a` and `upvar 1 x b` alias the *same* caller
    // variable `x`, so `a` and `b` may alias each other. The
    // caller-side node is keyed on `x` alone, letting union-find
    // collapse both declarations into a single alias set.
    let ssa = make_ssa_with_entry_stmts(vec![
        call("upvar", &["1", "x", "a"]),
        call("upvar", &["1", "x", "b"]),
    ]);
    let sets = compute_aliases(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(sets.len(), 1, "shared-caller upvars must merge");
    let set = &sets[0];
    assert!(set.contains_name("a"));
    assert!(set.contains_name("b"));
    assert!(set.contains_name("x"));
}

#[test]
fn compute_aliases_global_variable_pair() {
    crate::install_surfaces();
    let ssa = make_ssa_with_entry_stmts(vec![call("global", &["shared"])]);
    let sets = compute_aliases(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(sets.len(), 1);
    let set = &sets[0];
    // Global and Local kinds for the same name merge.
    assert!(
        set.locations
            .iter()
            .any(|l| l.kind == MemoryLocationKind::Global)
    );
    assert!(
        set.locations
            .iter()
            .any(|l| l.kind == MemoryLocationKind::Local)
    );
    assert!(set.reason.contains("global"));
}

#[test]
fn compute_aliases_empty_when_no_aliasing_commands() {
    crate::install_surfaces();
    let ssa = make_ssa_with_entry_stmts(vec![call("set", &["x", "1"])]);
    assert_eq!(
        compute_aliases(
            &ssa,
            CommandRegistry::build_default().facts(),
            Some(test_context())
        )
        .len(),
        0
    );
    let memory = build_memory_ssa(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert!(memory.has_wildcard_aliasing);
    assert_eq!(memory.count_clobbers, 1);
}

#[test]
fn build_memory_ssa_empty_function() {
    crate::install_surfaces();
    let ssa = make_ssa_with_entry_stmts(Vec::new());
    let m = build_memory_ssa(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(m.alias_sets, [] as [tcl_lowering::memory_ssa::AliasSet; 0]);
    assert_eq!(m.memory_ops, [] as [tcl_lowering::memory_ssa::MemoryOp; 0]);
    assert_eq!(m.count_defs, 0);
    assert_eq!(m.count_uses, 0);
    assert_eq!(m.count_clobbers, 0);
}

#[test]
fn build_memory_ssa_emits_clobber_for_eval() {
    crate::install_surfaces();
    let ssa = make_ssa_with_entry_stmts(vec![call("eval", &["foo"])]);
    let m = build_memory_ssa(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(m.count_clobbers, 1);
    assert_eq!(m.memory_ops[0].kind, MemoryOpKind::Clobber);
    assert_eq!(m.memory_ops[0].location.name, "*");
}

#[test]
fn build_memory_ssa_emits_clobber_for_upframe() {
    crate::install_surfaces();
    // A static-body `uplevel 1 {…}` lowers to `Statement::UpFrame`;
    // its body runs in the caller's frame and clobbers aliased
    // memory just like the dynamic `uplevel` barrier.
    let upframe = Statement::UpFrame {
        span: tcl_lexer::Span::new(0, 0),
        frame_shift: 1,
        absolute: false,
        body: tcl_binding::command_binding::ir::Script::new(),
        tokens: None,
    };
    assert!(is_clobber(
        &upframe,
        CommandRegistry::build_default().facts(),
        Some(test_context())
    ));
    let ssa = make_ssa_with_entry_stmts(vec![upframe]);
    let m = build_memory_ssa(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(m.count_clobbers, 1);
    assert_eq!(m.memory_ops[0].kind, MemoryOpKind::Clobber);
}

#[test]
fn build_memory_ssa_tracks_aliased_def_and_use() {
    crate::install_surfaces();
    // global shared; then a statement that uses+defs shared.
    let entry = BlockId(0);
    let mut ssa = SsaFunction::trivial("::test", entry, vec!["entry".into()]);
    let shared = ssa.intern_var("shared");
    let mut stmts: Vec<SsaStatement> = Vec::new();
    stmts.push(SsaStatement {
        statement: call("global", &["shared"]),
        uses: HashMap::new(),
        defs: HashMap::new(),
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    });
    let mut defs = HashMap::new();
    defs.insert(shared, 1);
    stmts.push(SsaStatement {
        statement: call("set", &["shared", "1"]),
        uses: HashMap::new(),
        defs,
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    });
    let mut uses = HashMap::new();
    uses.insert(shared, 1);
    stmts.push(SsaStatement {
        statement: call("puts", &["$shared"]),
        uses,
        defs: HashMap::new(),
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    });

    ssa.blocks.insert(
        entry,
        SsaBlock {
            name: "entry".into(),
            phis: Vec::new(),
            statements: stmts,
            entry_versions: HashMap::new(),
            exit_versions: HashMap::new(),
        },
    );
    ssa.dominator_tree.insert(entry, Vec::new());
    let m = build_memory_ssa(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    assert_eq!(m.count_defs, 1);
    assert_eq!(m.count_uses, 1);
    // Version for def must be > version visible at preceding
    // `global` statement (which emitted no memory op).
    let def_op = m
        .memory_ops
        .iter()
        .find(|o| o.kind == MemoryOpKind::Def)
        .expect("def present");
    let load_op = m
        .memory_ops
        .iter()
        .find(|o| o.kind == MemoryOpKind::Use)
        .expect("use present");
    assert!(
        load_op.reaching_version > def_op.version,
        "an unstamped invocation must preserve its wildcard clobber"
    );
}

#[test]
fn self_referential_aliased_write_reads_incoming_version() {
    crate::install_surfaces();
    // `global shared`; `set shared 0`; then a self-referential
    // `set shared [expr {$shared + 1}]` that both reads and writes `shared`
    // in one statement. The read must carry the version *reaching* the
    // statement, strictly below the version the statement defines — tagging
    // it with the post-def counter would record the write as its own
    // reaching def.
    let entry = BlockId(0);
    let mut ssa = SsaFunction::trivial("::test", entry, vec!["entry".into()]);
    let shared = ssa.intern_var("shared");
    let mut stmts: Vec<SsaStatement> = Vec::new();
    stmts.push(SsaStatement {
        statement: call("global", &["shared"]),
        uses: HashMap::new(),
        defs: HashMap::new(),
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    });
    let mut defs1 = HashMap::new();
    defs1.insert(shared, 1);
    stmts.push(SsaStatement {
        statement: call("set", &["shared", "0"]),
        uses: HashMap::new(),
        defs: defs1,
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    });
    let mut uses = HashMap::new();
    uses.insert(shared, 1);
    let mut defs2 = HashMap::new();
    defs2.insert(shared, 2);
    stmts.push(SsaStatement {
        statement: call("set", &["shared", "[expr {$shared + 1}]"]),
        uses,
        defs: defs2,
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    });
    ssa.blocks.insert(
        entry,
        SsaBlock {
            name: "entry".into(),
            phis: Vec::new(),
            statements: stmts,
            entry_versions: HashMap::new(),
            exit_versions: HashMap::new(),
        },
    );
    ssa.dominator_tree.insert(entry, Vec::new());
    let m = build_memory_ssa(
        &ssa,
        CommandRegistry::build_default().facts(),
        Some(test_context()),
    );
    // The def and use from the self-referential statement (index 2).
    let self_def = m
        .memory_ops
        .iter()
        .find(|o| o.kind == MemoryOpKind::Def && o.statement_index == 2)
        .expect("self-ref def");
    let self_use = m
        .memory_ops
        .iter()
        .find(|o| o.kind == MemoryOpKind::Use && o.statement_index == 2)
        .expect("self-ref use");
    assert!(
        self_use.reaching_version < self_def.version,
        "use must read the pre-write version (use {}, def {})",
        self_use.reaching_version,
        self_def.version,
    );
}

#[test]
fn argument_boundary_omits_outer_dispatch_but_retains_nested_and_missing_read_effects() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    for (source, clobbers) in [
        ("unknown-wrapper {[opaque]}", false),
        ("unknown-wrapper [opaque]", true),
        ("unknown-wrapper $x", true),
    ] {
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .pop()
                .unwrap();
        let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            &segment,
        );
        tokens.synthetic =
            Some(tcl_binding::command_binding::ir::SyntheticMarker::EvaluatedArguments);
        let mut statement = call(segment.name(), &[]);
        if let Statement::Call {
            tokens: retained,
            args,
            ..
        } = &mut statement
        {
            *retained = Some(tokens);
            *args = segment.args().to_vec();
        }
        assert_eq!(
            is_clobber(&statement, registry.facts(), None),
            clobbers,
            "{source}"
        );
    }
}
