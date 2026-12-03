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
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_compiler::value_transfer::*;
use tcl_lexer::LexerConfig;
use tcl_lexer::Span;
use tcl_values::lattice::ConstValue;
use tcl_values::lattice::LatticeValue;

/// A whole-array writer's evaluated element writes reach the lattice:
/// `array set arr {k1 v1 k2 v2}` names `arr(k1)` and `arr(k2)`, which the
/// SSA fans out as may-writes of the array's known elements, and each
/// takes the written value rather than its join with the prior version.
/// An element the pairs do not name stays a may-write and widens, and a
/// dynamic-key write (`set arr($i) x`) still joins every element it may
/// have hit with its prior.
#[test]
fn an_array_set_writes_the_elements_it_names() {
    crate::install_surfaces();
    let source = "proc p {i} {\n    set arr(k3) keep\n    array set arr {k1 v1 k2 v2}\n    \
                      puts \"$arr(k1) $arr(k2) $arr(k3)\"\n    set arr($i) x\n    puts $arr(k1)\n}\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    let value = |name: &str, version: u32| {
        let symbol = function.ssa.var_symbol(name).expect("the variable");
        function.sccp.values.get(&(symbol, version)).cloned()
    };
    let text = |value: &str| Some(LatticeValue::Const(ConstValue::String(value.into())));
    assert_eq!(value("arr(k1)", 1), text("v1"));
    assert_eq!(value("arr(k2)", 1), text("v2"));
    assert_eq!(value("arr(k3)", 1), text("keep"));
    assert_eq!(
        value("arr(k3)", 2),
        Some(LatticeValue::Overdefined),
        "an element the pairs do not name is a may-write"
    );
    assert_ne!(
        value("arr(k1)", 2),
        text("v1"),
        "a dynamic key may have hit the element"
    );
}

/// A destructuring route resolves its targets' roles over the values the
/// lattice proves: a substituted subject no
/// longer hides them, so `regexp` writes its match variable, `lassign`
/// both of its targets, and a no-match preserves its target — tclsh 8.5
/// to 9.1 print `aa`, `1 2` and `before`.
#[test]
fn adjacent_command_substitutions_do_not_fold_as_one_call() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (word, expected) in [
        ("[string length ab][string length cde]", "23"),
        (r#""[string length ab][string length cde]""#, "23"),
        (r#""[string length ab]x[string length c]""#, "2x1"),
    ] {
        let source = format!("proc p {{}} {{ set x {word}; return $x }}");
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
            &source,
            registry.facts(),
            false,
            "tcl8.6",
        );
        let function = fixture_id_if_present(&unit.procedures, "::p")
            .and_then(|id| unit.procedures.get(&id))
            .expect("the procedure");
        let symbol = function.ssa.var_symbol("x").expect("the variable");
        let value = function.sccp.values.get(&(symbol, 1));
        assert!(
            matches!(value, Some(LatticeValue::Overdefined))
                || matches!(value, Some(LatticeValue::Const(ConstValue::String(text)))
                    if text.as_str() == expected),
            "{word}: {value:?}"
        );
    }
}

#[test]
fn adjacent_command_substitutions_do_not_fold_as_one_loop_list() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "proc p {} { foreach v [list a][list b] {puts $v} }";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    let symbol = function.ssa.var_symbol("v").expect("the variable");
    for ((name, _), value) in &function.sccp.values {
        if *name == symbol {
            assert!(
                !matches!(value, LatticeValue::Const(ConstValue::String(text))
                    if text.as_str() != "ab"),
                "{value:?}"
            );
        }
    }
}

#[test]
fn a_proven_subject_resolves_the_targets_roles() {
    crate::install_surfaces();
    let source = "proc p {} {\n    set s aab\n    regexp {(a+)b} $s -> g\n    \
                      set l {1 2}\n    lassign $l a b\n    set t zz\n    set m before\n    \
                      regexp {(x)} $t -> m\n    puts \"$g $a $b $m\"\n}\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    let last = |name: &str| {
        let symbol = function.ssa.var_symbol(name).expect("the variable");
        function
            .sccp
            .values
            .iter()
            .filter(|((sym, _), _)| *sym == symbol)
            .max_by_key(|((_, version), _)| *version)
            .map(|(_, value)| value.clone())
    };
    let text = |value: &str| Some(LatticeValue::Const(ConstValue::String(value.into())));
    assert_eq!(last("g"), text("aa"));
    assert_eq!(last("a"), Some(LatticeValue::Const(ConstValue::int(1))));
    assert_eq!(last("b"), Some(LatticeValue::Const(ConstValue::int(2))));
    assert_eq!(last("m"), text("before"), "the no-match preserves `m`");
}

/// `proven_word_value` reads the lattice at the statement: a
/// word reading a variable a `set` gave a literal is that literal, one
/// reading a route's result carries the folded type the route states, a
/// quoted word is its runs and reads concatenated and a literal word its
/// text; the `$f` token is never the text `$f`. A word the lattice cannot
/// pin is `None`: a command substitution, and the same `$f` after a
/// branch redefines it.
#[test]
fn proven_word_value_reads_the_lattice_at_the_statement() {
    crate::install_surfaces();
    let source = "proc p {c} {\n    set f %d\n    set n [string length abc]\n    \
                      format $f $n \"x$f\" 7 [string length ab]\n    \
                      if {$c} { set f %s }\n    format $f 1\n}\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = LexerConfig::for_profile(registry.profile());
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    // The span of `word` in the first place `call` is written.
    let word_at = |call: &str, word: &str| {
        let start = source.find(call).expect("the call") + call.find(word).expect("the word");
        function
            .word_at(Span::new(
                u32::try_from(start).expect("offset"),
                u32::try_from(start + word.len()).expect("offset"),
            ))
            .expect("a word of a reached call")
    };
    let (first, word) = word_at("format $f $n", "$f");
    assert_eq!(word, 1);
    let value = |statement: StatementId, word: usize| {
        proven_word_value(function, statement, word, config)
            .map(|(value, folded)| (String::from_utf8(value.bytes).expect("text"), folded))
    };
    assert_eq!(value(first, 1), Some(("%d".to_owned(), None)));
    let (length, folded) = value(first, 2).expect("the route's result");
    assert_eq!(length, "3");
    assert_eq!(
        folded.and_then(|folded| folded.intrep),
        Some(tcl_registry::TclType::Int)
    );
    assert_eq!(value(first, 3), Some(("x%d".to_owned(), None)));
    assert_eq!(value(first, 4), Some(("7".to_owned(), None)));
    assert_eq!(value(first, 5), None, "a command substitution");
    assert_eq!(value(first, 0), None, "the command word");
    let (second, word) = word_at("format $f 1", "$f");
    assert_eq!(word, 1);
    assert_ne!(second, first);
    assert_eq!(value(second, 1), None, "a branch redefines `f`");
}

/// A loop header binds each binder of its plan the elements it is
/// assigned: `foreach {a b} {1 10 2 20 3} {…}` gives `a` the
/// set `{1 2 3}` and `b` the set `{10 20 ""}`, the empty string where the
/// last iteration runs past the list's end; a repeated binder holds its
/// last position's element (`foreach {c c} {x y z w}` gives `c` `{y w}`).
#[test]
fn a_loop_header_binds_each_binder_its_elements() {
    crate::install_surfaces();
    let source = "proc p {} {\n    foreach {a b} {1 10 2 20 3} {\n        puts $a$b\n    }\n    \
                      foreach {c c} {x y z w} {\n        puts $c\n    }\n}\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    let set_of = |texts: &[&str]| {
        LatticeValue::constset(
            texts
                .iter()
                .map(|text| tcl_compiler::sccp::parse_literal_value(text))
                .collect(),
        )
    };
    let holds = |name: &str, expected: &LatticeValue| {
        let symbol = function.ssa.var_symbol(name).expect("the variable");
        function
            .sccp
            .values
            .iter()
            .any(|((sym, _), value)| *sym == symbol && value == expected)
    };
    assert!(
        holds("a", &set_of(&["1", "2", "3"])),
        "{:?}",
        function.sccp.values
    );
    assert!(
        holds("b", &set_of(&["10", "20", ""])),
        "{:?}",
        function.sccp.values
    );
    assert!(
        holds("c", &set_of(&["y", "w"])),
        "{:?}",
        function.sccp.values
    );
}

/// The driver records each executable `subst` call's template-word
/// plan over the settled lattice: `set opt -novariables; subst
/// $opt {hello $name}` reads the proven switch, so the template's
/// `$name` is no read (tclsh 8.4 to 9.1 print `hello $name`); each record
/// carries its template word's token span, the plan's own spans offsets
/// into it; a call in a block the solver never reaches is not recorded.
#[test]
fn a_subst_call_records_its_template_plan() {
    use tcl_registry::substitution::SubstitutionKinds;
    crate::install_surfaces();
    let source = "proc p {} {\n    set opt -novariables\n    subst $opt {hello $name}\n    \
                      subst -nocommands {a$b}\n    if {0} { subst {dead $x} }\n}\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    let records = &function.sccp.template_plans;
    let word = |text: &str| {
        let start = source.find(text).expect("the word");
        let at = |offset: usize| u32::try_from(offset).expect("a short source");
        Span::new(at(start), at(start + text.len()))
    };
    assert_eq!(
        records.iter().map(|record| record.span).collect::<Vec<_>>(),
        // A braced word's token runs from its `{` to its content's end.
        [word("{hello $name"), word("{a$b")],
        "{records:?}"
    );
    assert_eq!(
        records[0].plan.kinds,
        SubstitutionKinds {
            backslashes: true,
            commands: true,
            variables: false,
        }
    );
    assert!(records[0].plan.reads.is_empty(), "{records:?}");
    assert!(records[0].plan.braced && !records[0].plan.dynamic);
    let reads: Vec<(&str, Span)> = records[1]
        .plan
        .reads
        .iter()
        .map(|read| (read.name.as_str(), read.span))
        .collect();
    assert_eq!(reads, [("b", Span::new(2, 4))]);
}

/// The selection records of `::p` in `source` under `dialect`.
fn selections_of(source: &str, dialect: &str) -> Vec<tcl_compiler::sccp::SelectionRecord> {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        dialect,
    );
    fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure")
        .sccp
        .selections
        .clone()
}

/// The driver records each executable opaque case-list statement's
/// selection over the settled lattice: the record's arm indices
/// count the command's pattern and body pairs against the statement's
/// arms, whose pattern spans it keeps in order, so the index one past
/// them names the final `default` the statement keeps as its default
/// body — `abc` selects `a*`, a literal `zzz` the default, and a
/// finite subject one arm per member. A subject with no proven value,
/// and a flattened exact switch, which is no statement at all, record
/// nothing; `case`'s statement records through the command its binding
/// site names. Each answer is tclsh 8.6.18's.
#[test]
fn an_opaque_switch_records_its_selection() {
    crate::install_surfaces();
    let source = "proc p {x} {\n\
                      set s abc\n\
                      switch -glob -- $s {a* {set r A} default {set r D}}\n\
                      switch -glob -- zzz {a* {set r A} default {set r D}}\n\
                      switch -glob -- $x {a* {set r A} default {set r D}}\n\
                      if {$x} {set t b} else {set t a}\n\
                      switch -glob -- $t {a {set r A} b {set r B} default {set r D}}\n\
                      switch -- $s {abc {set r A} default {set r D}}\n\
                      case abc in a* {set r A} default {set r D}\n\
                      }\n";
    let records = selections_of(source, "tcl8.6");
    let at = |nth: usize, text: &str| {
        let start = source.match_indices(text).nth(nth).expect("the word").0;
        let at = |offset: usize| u32::try_from(offset).expect("a short source");
        Span::new(at(start), at(start + text.len()))
    };
    assert_eq!(records.len(), 4, "{records:#?}");
    // `abc` selects the first arm, whose body runs.
    assert_eq!(records[0].fact.selected, [Some(0)]);
    assert_eq!(records[0].fact.bodies, [Some(0)]);
    assert_eq!(records[0].arm_pattern_spans, [at(0, "a*")]);
    assert!(!records[0].is_default(0));
    // A literal subject no pattern matches selects the default: the
    // index one past the kept arms.
    assert_eq!(records[1].fact.selected, [Some(1)]);
    assert_eq!(records[1].arm_pattern_spans, [at(1, "a*")]);
    assert!(records[1].is_default(1));
    // A finite subject records one arm per member.
    let mut members = records[2].fact.selected.clone();
    members.sort_unstable();
    assert_eq!(members, [Some(0), Some(1)]);
    assert_eq!(
        records[2].arm_pattern_spans,
        [at(0, "a {set r A} b"), at(0, "b {set r B}")]
            .map(|span| Span::new(span.start(), span.start() + 1))
    );
    // `case` records through its binding site; its statement spans the
    // whole command.
    assert_eq!(records[3].fact.selected, [Some(0)]);
    assert_eq!(records[3].span.start(), at(0, "case abc").start());
    assert!(
        records
            .iter()
            .all(|record| record.fact.writes.iter().all(Vec::is_empty))
    );
}

/// A delimited fall-through body reads two ways on 9.1b0, and
/// the statement carries each word's delimiters to the transfer: `a`
/// falls through a quoted or braced `-` into `b`'s body under 8.6 and
/// 9.0, and no selection is recorded under a profile that may be 9.1;
/// a bare `-` records under every one.
#[test]
fn a_delimited_fallthrough_body_records_no_selection_under_91() {
    crate::install_surfaces();
    for (body, under_91) in [("\"-\"", false), ("{-}", false), ("-", true)] {
        let source =
            format!("proc p {{}} {{\nset s a\nswitch -glob -- $s a {body} b {{set r B}}\n}}\n");
        for dialect in ["tcl8.6", "tcl9.0", "tcl9.1", "tcl"] {
            let records = selections_of(&source, dialect);
            let recorded = matches!(dialect, "tcl8.6" | "tcl9.0") || under_91;
            assert_eq!(records.len(), usize::from(recorded), "{dialect}: {body}");
            if recorded {
                assert_eq!(records[0].fact.selected, [Some(0)], "{dialect}: {body}");
                assert_eq!(records[0].fact.bodies, [Some(1)], "{dialect}: {body}");
            }
        }
    }
}

/// Each arm no member of the subject runs the body of is a `Selected`
/// branch fact — no target, `false`, its pattern's text and span, and
/// the block holding the statement — beside the record, and no
/// reachability is applied for it: every block stays executable and no
/// decided branch appears. The final `default` has no pattern, so it is
/// never one; an arm a `-` body passes through to a running body is not.
#[test]
fn an_unreached_arm_is_a_selected_branch_fact() {
    use tcl_compiler::sccp::BranchFactKind;
    crate::install_surfaces();
    let source = "proc p {} {\n\
                      set s abc\n\
                      switch -glob -- $s {a* {set r A} b* {set r B} default {set r D}}\n\
                      switch -glob -- $s {a* - z* {set r A} y* {set r B}}\n\
                      }\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    let facts = &function.sccp.constant_branches;
    assert!(
        facts
            .iter()
            .all(|fact| fact.kind == BranchFactKind::Selected)
    );
    let patterns: Vec<&str> = facts.iter().map(|fact| fact.condition.as_str()).collect();
    // `abc` selects `a*` (and, through `-`, `z*`'s body) in the second
    // statement: only `y*` is never run there.
    assert_eq!(patterns, ["b*", "y*"], "{facts:#?}");
    let start = source.find("b* {").expect("the arm");
    let at = |offset: usize| u32::try_from(offset).expect("a short source");
    assert_eq!(facts[0].span, Some(Span::new(at(start), at(start + 2))));
    for fact in facts {
        assert!(!fact.value && fact.taken_target.is_empty() && fact.not_taken_target.is_empty());
        assert!(
            function
                .cfg
                .block_by_name(&fact.block)
                .is_some_and(|block| block
                    .statements
                    .iter()
                    .any(|statement| matches!(statement, Statement::Switch { .. }))),
            "the block holding the statement: {fact:?}"
        );
    }
    assert_eq!(
        function.sccp.executable_blocks.len(),
        function.cfg.blocks.len()
    );
}

/// A module that defines its own `switch` is not trusted to select as
/// the builtin does: its opaque statement stays, and records nothing.
#[test]
fn a_redefined_switch_records_no_selection() {
    crate::install_surfaces();
    let source = "proc switch {args} {return x}\n\
                      proc p {} {\nswitch -glob -- abc {a* {set r A} default {set r D}}\n}\n";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
        source,
        registry.facts(),
        false,
        "tcl8.6",
    );
    let function = fixture_id_if_present(&unit.procedures, "::p")
        .and_then(|id| unit.procedures.get(&id))
        .expect("the procedure");
    assert!(
        function
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .any(|statement| matches!(statement.statement, Statement::Switch { .. })),
        "the opaque statement"
    );
    assert_eq!(
        function.sccp.selections,
        [] as [tcl_compiler::sccp::SelectionRecord; 0]
    );
}
