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

#[test]
fn count_ranges_join_and_saturate_soundly() {
    let one = CountRange::ZERO.add_one();
    assert!(one.may_be_live());
    assert!(!one.remove_exact().may_be_live());
    // A removal that may not have matched keeps the upper bound.
    assert!(one.remove_maybe().may_be_live());
    assert!(one.join(CountRange::ZERO).may_be_live());
    assert!(!CountRange::ZERO.join(CountRange::ZERO).may_be_live());
    let mut saturated = CountRange::ZERO;
    for _ in 0..=COUNT_SATURATION {
        saturated = saturated.add_one();
    }
    assert_eq!(saturated.hi, None);
    // A saturated count can never prove absence again.
    let mut removed = saturated;
    for _ in 0..=COUNT_SATURATION {
        removed = removed.remove_exact();
    }
    assert!(removed.may_be_live());
}

#[test]
fn namespace_alias_targets_qualify_each_written_word() {
    // tclsh 8.6/9.0/9.1: with `set ::v glob; namespace eval : {variable v colon}`,
    // `namespace upvar : v l` reads `colon` and `namespace upvar ns ::v m` reads `glob`.
    assert_eq!(namespace_alias_target("ns", "v"), "ns::v");
    assert_eq!(namespace_alias_target("::a:::b", "v"), "a::b::v");
    assert_eq!(namespace_alias_target("ns", "::v"), "v");
    assert_eq!(namespace_alias_target(":", "v"), ":::v");
    assert_ne!(namespace_alias_target(":", "v"), normalise_name("v"));
}

#[test]
fn an_alias_on_one_predecessor_only_loses_its_target_either_way_round() {
    // A local aliased on one path and left alone on the other may or may
    // not be an alias after the join, so its target must become unknown.
    // Keeping the concrete target would check the target cell's traces
    // while a trace on the unaliased local cell went unnoticed.
    let with_link = |local: &str, target: Option<&str>| {
        let mut ledger = AliasLedger::default();
        ledger.record(local.to_owned(), target.map(str::to_owned));
        ledger
    };
    let aliased = with_link("counter", Some("shared"));
    let empty = AliasLedger::default();

    let mut forward = aliased.clone();
    forward.join(&empty);
    let mut reverse = empty.clone();
    reverse.join(&aliased);

    assert_eq!(
        forward, reverse,
        "the join must not depend on predecessor visit order"
    );
    assert_eq!(forward.links, vec![("counter".to_owned(), None)]);

    // Agreeing predecessors keep the precise target.
    let mut agreed = aliased.clone();
    agreed.join(&aliased);
    assert_eq!(
        agreed.links,
        vec![("counter".to_owned(), Some("shared".to_owned()))]
    );

    // Disagreeing targets weaken to unknown.
    let mut disagreed = aliased.clone();
    disagreed.join(&with_link("counter", Some("other")));
    assert_eq!(disagreed.links, vec![("counter".to_owned(), None)]);
}

#[test]
fn removing_the_last_step_registration_clears_the_step_hazard() {
    // The step hazard is derived, not latched: a stored flag could only
    // ever be set, so removing the last `enterstep` registration would
    // suppress reuse forever with no observer live.
    let mut ledger = TraceLedger::default();
    let key = TraceKey {
        operations: vec![TraceOperation::EnterStep],
        prefix: Some("observe".to_owned()),
    };
    assert!(
        !ledger.step_hazard(),
        "an empty ledger has no step observer"
    );

    ledger.cell_mut("llength").expect("cell").add(key.clone());
    assert!(ledger.step_hazard());

    ledger.cell_mut("llength").expect("cell").remove(&key);
    assert!(
        !ledger.step_hazard(),
        "the last step registration was proven removed"
    );

    // A non-step registration never raises the hazard, and an unknown
    // cell always does.
    ledger.cell_mut("llength").expect("cell").add(TraceKey {
        operations: vec![TraceOperation::Enter],
        prefix: Some("observe".to_owned()),
    });
    assert!(!ledger.step_hazard());
    ledger.cell_mut("llength").expect("cell").unknown = true;
    assert!(ledger.step_hazard());
}

#[test]
fn normalisation_equates_global_spellings_only() {
    assert_eq!(normalise_name("::llength"), "llength");
    assert_eq!(normalise_name("llength"), "llength");
    assert_eq!(normalise_name("::::llength"), "llength");
    assert_eq!(normalise_name("foo::llength"), "foo::llength");
    assert_eq!(normalise_name("::foo::::bar"), "foo::bar");
    assert!(matches!(normalise_name("plain"), Cow::Borrowed(_)));
}

#[test]
fn variable_references_parse_scalars_elements_and_dynamic_elements() {
    let config = tcl_lexer::LexerConfig::for_profile(Some(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    ));
    let scalar = parse_variable_reference("$items", config).expect("scalar parses");
    assert_eq!(scalar.base, "items");
    assert!(matches!(scalar.element, ElementAccess::Scalar));
    let braced = parse_variable_reference("${a(1)}", config).expect("braced element parses");
    assert_eq!(braced.base, "a");
    assert!(matches!(braced.element, ElementAccess::Known("1")));
    let dynamic = parse_variable_reference("$a($i)", config).expect("dynamic element parses");
    assert!(matches!(dynamic.element, ElementAccess::Dynamic));
    assert!(
        parse_variable_reference("$a([cmd])", config).is_none() || {
            // A bracketed element must never be treated as a literal.
            matches!(
                parse_variable_reference("$a([cmd])", config)
                    .expect("parsed")
                    .element,
                ElementAccess::Dynamic
            )
        }
    );
    assert!(parse_variable_reference("$", config).is_none());
    assert!(parse_variable_reference("${unclosed", config).is_none());
}

#[test]
fn source_reference_grammar_keeps_literal_names_and_unknown_indexes() {
    let c8 = tcl_lexer::LexerConfig::for_profile(Some(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    ));
    let jim = tcl_lexer::LexerConfig::for_profile(Some(
        tcl_registry::model::ingress::resolve_known_environment("jimtcl")
            .unwrap()
            .unit_profile(),
    ));
    for name in ["", "$literal", "[literal]", " with space "] {
        let spelling = format!("${{{name}}}");
        let selected = parse_variable_reference(&spelling, c8).unwrap();
        assert_eq!(selected.base, name);
        assert!(matches!(selected.element, ElementAccess::Scalar));
    }
    assert!(parse_variable_reference("$café", c8).is_none());
    assert_eq!(parse_variable_reference("$café", jim).unwrap().base, "café");
    assert!(parse_variable_reference("items", c8).is_none());
    assert!(parse_variable_reference("$items suffix", c8).is_none());
    let escaped = parse_variable_reference(r"$a(\x31)", c8).unwrap();
    assert!(matches!(escaped.element, ElementAccess::Dynamic));
    let literal = parse_variable_reference(r"${a(\x31)}", c8).unwrap();
    assert!(matches!(literal.element, ElementAccess::Known(r"\x31")));
    let mut state = WorldContents::entry(DispatchEntryAssumption::PristineRegistryWorld);
    state
        .variable_traces
        .cell_mut("other")
        .unwrap()
        .add(TraceKey {
            operations: vec![TraceOperation::Read],
            prefix: Some("observe".to_owned()),
        });
    assert!(state.variable_access_may_observe("$untraced"));
    state.variable_grammar = Some(c8);
    assert!(!state.variable_access_may_observe("$untraced"));
    assert!(state.variable_access_may_observe("$other"));
    let mut quiet = WorldContents::entry(DispatchEntryAssumption::PristineRegistryWorld);
    quiet.variable_grammar = Some(c8);
    assert!(!quiet.variable_access_may_observe("$ordinary"));
    assert!(quiet.variable_access_may_observe("$a([arbitrary_command])"));
    assert!(quiet.variable_access_may_observe("$a($index)"));
}

#[test]
fn variable_trace_observation_respects_element_relations() {
    let mut ledger = TraceLedger::default();
    let key = || TraceKey {
        operations: vec![TraceOperation::Read],
        prefix: Some("observe".to_owned()),
    };
    ledger.cell_mut("a(1)").expect("cell").add(key());
    assert!(ledger.variable_access_may_observe("a", &ElementAccess::Known("1")));
    assert!(ledger.variable_access_may_observe("a", &ElementAccess::Dynamic));
    assert!(!ledger.variable_access_may_observe("a", &ElementAccess::Scalar));
    assert!(!ledger.variable_access_may_observe("a", &ElementAccess::Known("2")));
    ledger.cell_mut("b").expect("cell").add(key());
    assert!(ledger.variable_access_may_observe("b", &ElementAccess::Scalar));
    assert!(ledger.variable_access_may_observe("b", &ElementAccess::Known("9")));
    assert!(!ledger.variable_access_may_observe("c", &ElementAccess::Scalar));
}

#[test]
fn observer_names_and_alias_targets_keep_literal_sigils_and_keys() {
    let mut state = WorldContents::entry(DispatchEntryAssumption::PristineRegistryWorld);
    state.variable_grammar = Some(tcl_lexer::LexerConfig::for_profile(Some(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    )));
    let key = || TraceKey {
        operations: vec![TraceOperation::Read],
        prefix: Some("observe".to_owned()),
    };
    state.variable_traces.cell_mut("$b").unwrap().add(key());
    assert!(state.variable_name_may_observe("$b"));
    assert!(!state.variable_name_may_observe("b"));
    assert!(state.variable_access_may_observe("${$b}"));
    state.aliases.links.push(("view".into(), Some("$b".into())));
    assert!(state.variable_access_may_observe("$view"));

    state
        .variable_traces
        .cell_mut("a($key)")
        .unwrap()
        .add(key());
    state
        .aliases
        .links
        .push(("element".into(), Some("a($key)".into())));
    assert!(state.variable_access_may_observe("$element"));
    assert!(!state.variable_name_may_observe("a(other)"));
}
