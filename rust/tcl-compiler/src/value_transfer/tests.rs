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

use super::*;
use tcl_registry::value_transfer::{
    BodyRegion, EvaluationState, FactDomain, OperandId, TypeFacts, WordStructure,
};

/// A recorded word has the value Tcl substitutes, or none: a bare or
/// quoted word has its escapes decoded, and an escaped `$` or `[` is data;
/// a braced word is its content with the line continuation collapsed and
/// nothing else decoded; a word with a live substitution, which an escaped
/// backslash before the `$` does not hide, has no value.
#[test]
fn a_recorded_word_has_the_value_tcl_substitutes() {
    let config = LexerConfig::default();
    let value =
        |text: &str, braced: bool| recorded_word_value(text, braced, &config).map(Cow::into_owned);
    for (text, braced, expected) in [
        (r"a\nb", false, Some("a\nb")),
        (r"a\tb", false, Some("a\tb")),
        (r"a\\b", false, Some(r"a\b")),
        (r"a\$b", false, Some("a$b")),
        (r"a\[b", false, Some("a[b")),
        (r"a\b", true, Some(r"a\b")),
        ("a\\\nb", true, Some("a b")),
        ("${x}", true, Some("${x}")),
        ("a${x}b", false, None),
        ("a[b]", false, None),
        (r"\\$x", false, None),
    ] {
        assert_eq!(
            value(text, braced).as_deref(),
            expected,
            "{text:?} braced: {braced}"
        );
    }
}

#[test]
fn split_head_basic() {
    assert_eq!(split_head("cmd arg1 arg2"), ("cmd", Some("arg1 arg2")));
    assert_eq!(split_head("  cmd"), ("cmd", None));
    assert_eq!(split_head(""), ("", None));
}

struct PositionedExpressionInputs<'a> {
    inner: &'a dyn AnalysisInputs,
    config: LexerConfig,
    calls: RefCell<Vec<(String, u32, u32)>>,
    prepared: RefCell<Option<ExprNode>>,
}

#[test]
fn expression_services_forward_full_config_and_inclusive_unicode_child_positions() {
    // naming.expression.original-positioned-analysis-services
    // docs/design/analysis/name-resolution-proofs/expression-original-positioned-analysis-services.md
    // Test inputs supply a software result; this proves callback/config transport only.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let inner = tcl_registry::value_transfer::LiteralInputs::new("expr", None, &[], Some(profile));
    let config = LexerConfig {
        expand_syntax: false,
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..LexerConfig::for_profile(Some(profile))
    };
    let inputs = PositionedExpressionInputs {
        inner: &inner,
        config,
        calls: RefCell::new(Vec::new()),
        prepared: RefCell::new(None),
    };
    let identity = ValueIdentity(1);
    let member = ExactValue::from_literal("unused");
    let pinned = tcl_registry::value_transfer::PinnedInputs::new(&inputs, identity, &member);
    assert_eq!(pinned.source_lexer_config(), Some(config));
    for (text, result, expected) in [
        ("[leaf] + 1", "8", Some((0, 5))),
        (r#""é:[leaf]" eq "é:7""#, "1", Some((4, 9))),
        (r#""${a{b}" eq "7""#, "1", None),
    ] {
        inputs.calls.borrow_mut().clear();
        let node = crate::expr_parser::parse_expr_with_syntax_context(
            text,
            &expression_parse_context(&pinned),
        );
        let mut budget = Budget::evaluation();
        let evaluation = ExpressionEvaluation {
            expression: Expression::Parsed(&node),
            policy: FoldPolicy::for_profile(None, Some(profile)),
            nested: NestedPolicy::EffectFreeOnly,
            head: None,
        };
        let answer = evaluation.evaluate(&pinned, &mut budget);
        let EvalAnswer::Evaluated(outcome) = answer else {
            panic!("actual grammar services: {text}: {answer:?}")
        };
        let ExactValueOrUnavailable::Exact(value) = outcome.result else {
            panic!("software result")
        };
        assert_eq!(value.bytes, result.as_bytes());
        assert_eq!(inputs.prepared.borrow().as_ref(), Some(&node));
        let calls = inputs.calls.borrow();
        assert_eq!(
            calls.as_slice(),
            expected.map_or_default(|(start, end)| vec![("leaf".into(), start, end)])
        );
    }
    assert_eq!(
        profile.grammar.braced_var,
        tcl_dialect::BracedVarStyle::Tcl9Nesting
    );
}

#[test]
fn lattice_constants_round_trip_through_exact_values() {
    for c in [
        ConstValue::int(42),
        ConstValue::int(-7),
        ConstValue::float(1.5),
        ConstValue::boolean(true),
        ConstValue::String(" a ".into()),
        ConstValue::String("a\0b".into()),
        ConstValue::String("a\\b".into()),
        ConstValue::String("08".into()),
    ] {
        assert_eq!(exact_to_const(&const_to_exact(&c)), Some(c));
    }
}

#[test]
fn lattice_projection_keeps_noncanonical_numeric_bytes_and_declines_nontext() {
    use tcl_registry::value_transfer::NumericValue;

    let mut value = ExactValue::text("010");
    value.numeric = Some(NumericValue::Int(10));
    assert_eq!(
        exact_to_const(&value),
        Some(ConstValue::String("010".into()))
    );
    value.bytes = vec![0xff];
    assert_eq!(exact_to_lattice(&value), LatticeValue::Overdefined);
}

#[test]
fn lattice_text_joins_equal_contents_without_retaining_native_representation() {
    use tcl_registry::value_transfer::RepresentationEvidence;

    let text = ExactValue::text("key value");
    let mut list = text.clone();
    list.representation = RepresentationEvidence::Constructed(tcl_registry::TclType::List);
    let joined = crate::sccp::join(&exact_to_lattice(&text), &exact_to_lattice(&list));
    let LatticeValue::Const(value) = joined else {
        panic!("equal contents should remain one constant, got {joined:?}");
    };
    assert_eq!(const_to_exact(&value), text);
}

/// A whole reference retains its selected release's closing rule. A lowered
/// quoted `expr` word spells `${a} + ${b}`, which starts and ends like one
/// braced reference and is not the variable `a} + ${b`. The `${…}`
/// closer is the release rule's: `${a{b}c}` is one reference
/// under 9.x and `${a{b}` followed by `c}` under 8.x.
#[test]
fn a_simple_reference_is_one_reference_only() {
    use tcl_dialect::BracedVarStyle::{FirstClose, Tcl9Nesting};
    let config = |style| LexerConfig {
        braced_var: style,
        ..LexerConfig::default()
    };
    for style in [Tcl9Nesting, FirstClose] {
        assert_eq!(
            tcl_syntax::naming::whole_variable_reference_literal_name("$a", config(style)),
            Some("a")
        );
        assert_eq!(
            tcl_syntax::naming::whole_variable_reference_literal_name("${a b}", config(style)),
            Some("a b")
        );
        assert_eq!(
            tcl_syntax::naming::whole_variable_reference_literal_name("$::ns::v", config(style)),
            Some("::ns::v")
        );
        assert_eq!(
            tcl_syntax::naming::whole_variable_reference_literal_name("${a} + ${b}", config(style)),
            None
        );
        assert_eq!(
            tcl_syntax::naming::whole_variable_reference_literal_name("$a + $b", config(style)),
            None
        );
        assert_eq!(
            tcl_syntax::naming::whole_variable_reference_literal_name("a", config(style)),
            None
        );
    }
    assert_eq!(
        tcl_syntax::naming::whole_variable_reference_literal_name("${a{b}c}", config(Tcl9Nesting)),
        Some("a{b}c")
    );
    assert_eq!(
        tcl_syntax::naming::whole_variable_reference_literal_name("${a{b}c}", config(FirstClose)),
        None
    );
    assert_eq!(
        tcl_syntax::naming::whole_variable_reference_literal_name("${a\\}", config(FirstClose)),
        Some("a\\")
    );
    assert_eq!(
        tcl_syntax::naming::whole_variable_reference_literal_name("${a\\}", config(Tcl9Nesting)),
        None
    );
}

/// A `Raw` operand reads a variable only when it is one reference whose
/// name the release rules read alike: `${acc}` and `$acc` do, a
/// backslash or brace in the name never does, and neither does any
/// other `Raw` text.
#[test]
fn a_raw_operand_is_a_variable_only_when_every_rule_agrees() {
    use tcl_dialect::BracedVarStyle::{FirstClose, Tcl9Nesting};
    let config = |style| LexerConfig {
        braced_var: style,
        ..LexerConfig::default()
    };
    for style in [Tcl9Nesting, FirstClose] {
        assert_eq!(whole_variable_operand("${acc}", config(style)), Some("acc"));
        assert_eq!(whole_variable_operand("$acc", config(style)), Some("acc"));
        assert_eq!(whole_variable_operand("${a\\b}", config(style)), None);
        assert_eq!(whole_variable_operand("<switch_jump>", config(style)), None);
        assert_eq!(whole_variable_operand("$a + $b", config(style)), None);
    }
    assert_eq!(
        whole_variable_operand("${a{b}c}", config(Tcl9Nesting)),
        None
    );
}

/// A condition's truth as `if` reads it: a number is true when non-zero,
/// a boolean word is its value, and a beyond-wide integer's canonical
/// spelling is true when non-zero. A digit string with a leading zero is
/// no canonical spelling: under 8.x it reached the condition as text
/// because the grammar read it as an invalid octal, and `if {08}` raises
/// `expected boolean value but got "08"` on tclsh 8.5 and 8.6.
#[test]
fn a_condition_reads_only_canonical_digits_as_a_number() {
    let text = |t: &str| ExactValueOrUnavailable::Exact(ExactValue::text(t));
    assert_eq!(truth_of(&text("yes")), Some(true));
    assert_eq!(truth_of(&text("off")), Some(false));
    assert_eq!(truth_of(&text("123456789012345678901234")), Some(true));
    assert_eq!(truth_of(&text("-123456789012345678901234")), Some(true));
    assert_eq!(truth_of(&text("0")), Some(false));
    for undecided in ["08", "-08", "007", "00", "x"] {
        assert_eq!(truth_of(&text(undecided)), None, "{undecided}");
    }
    assert_eq!(
        truth_of(&ExactValueOrUnavailable::Exact(ExactValue::int(0))),
        Some(false)
    );
}

impl AnalysisInputs for PositionedExpressionInputs<'_> {
    fn invocation(&self) -> &ResolvedInvocationView<'_> {
        self.inner.invocation()
    }
    fn operand(&self, id: OperandId, domain: FactDomain) -> FactView {
        self.inner.operand(id, domain)
    }
    fn place(&self, id: OperandId) -> Result<PlaceRef, DeclineReason> {
        self.inner.place(id)
    }
    fn variable(&self, name: &str, domain: FactDomain) -> FactView {
        if name == "a{b" && domain == FactDomain::ExactValue {
            FactView::Exact(ExactValue::from_literal("7"), None)
        } else {
            self.inner.variable(name, domain)
        }
    }
    fn prior_store(&self, place: &PlaceRef, domain: FactDomain) -> FactView {
        self.inner.prior_store(place, domain)
    }
    fn word_structure(&self, id: OperandId) -> Result<WordStructure, DeclineReason> {
        self.inner.word_structure(id)
    }
    fn body(&self, id: OperandId) -> Result<BodyRegion, DeclineReason> {
        self.inner.body(id)
    }
    fn nested(&self, _script: &str, _state: &mut EvaluationState) -> EvalAnswer {
        panic!("positioned expression must retain its actual parser extent")
    }
    fn nested_expression_at(
        &self,
        script: &str,
        start: u32,
        end: u32,
        _state: &mut EvaluationState,
    ) -> EvalAnswer {
        self.calls.borrow_mut().push((script.into(), start, end));
        EvalAnswer::Evaluated(Box::new(InvocationOutcome {
            completion: CompletionOutcome::Normal,
            result: ExactValueOrUnavailable::Exact(ExactValue::from_literal("7")),
            nested_writes: Vec::new(),
            ordered_stores: Vec::new(),
            types: TypeFacts::default(),
            evidence: DependencyEvidence::default(),
        }))
    }
    fn source_lexer_config(&self) -> Option<LexerConfig> {
        Some(self.config)
    }
    fn prepare_expression_source(&self, expression: &ExprNode) {
        *self.prepared.borrow_mut() = Some(expression.clone());
    }
    fn math_function(&self, name: &str) -> Result<BindingIdentity, DeclineReason> {
        self.inner.math_function(name)
    }
    fn context(&self) -> &AnalysisContext {
        self.inner.context()
    }
}
