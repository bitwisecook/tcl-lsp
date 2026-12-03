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

//! Residual coverage for `src/refactor/datagroup.rs` — the
//! extract-to-data-group refactor (iRules / BIG-IP `class match` /
//! `class lookup` against a generated tmsh `ltm data-group internal`).
//!
//! ## Scope / proof discipline
//!
//! The `class` / `datagroup` construct is a **BIG-IP runtime feature, NOT
//! stock Tcl** — `class match`, `class lookup`, and the
//! `ltm data-group internal … { records { … } type ip }` tmsh stanza are
//! all F5 iRules-runtime-only.  There is no `tclsh` for them, so the
//! assertions here are **STRUCTURAL**: they pin the exact text edit and the
//! rendered data-group the refactor produces, plus the value-type inference
//! and the decline (`None`) edges.
//!
//! Only the handful of assertions that encode a *stock-Tcl-language* fact
//! (e.g. that a generated control-flow shape is `info complete`, or that an
//! IPv4/IPv6 literal is what C-Tcl would also treat as one) carry a
//! `// tclsh-proof:` note.

use tcl_lexer::{LexerConfig, LineIndex};
use tcl_lsp_core::refactor::{
    DataGroupDefinition, Refactoring, data_group_tcl, extract_to_datagroup,
    extract_to_datagroup_from_if, extract_to_datagroup_from_switch,
};
use tcl_registry::CommandRegistry;
use tcl_registry::model::ingress::static_context_for;

// Harness

/// The iRules registry (so `if` / `switch` / `class` are all modelled).
fn reg() -> &'static CommandRegistry {
    static_context_for("f5-irules").commands()
}

/// The document's lexing grammar — this whole module is iRules-only
/// (`class match` / `class lookup` are BIG-IP runtime constructs), matching
/// `reg()`.
fn config() -> LexerConfig {
    LexerConfig::from_grammar(tcl_registry::model::resolve_environment("f5-irules").grammar())
}

fn if_dg(source: &str, name: &str) -> Option<Refactoring> {
    let li = LineIndex::new(source);
    extract_to_datagroup_from_if(source, 0, name, reg().facts(), &li, config())
}

fn if_dg_at(source: &str, cursor: u32, name: &str) -> Option<Refactoring> {
    let li = LineIndex::new(source);
    extract_to_datagroup_from_if(source, cursor, name, reg().facts(), &li, config())
}

fn switch_dg(source: &str, name: &str) -> Option<Refactoring> {
    let li = LineIndex::new(source);
    extract_to_datagroup_from_switch(source, 0, name, reg().facts(), &li, config())
}

fn any_dg(source: &str, name: &str) -> Option<Refactoring> {
    let li = LineIndex::new(source);
    extract_to_datagroup(source, 0, name, reg().facts(), &li, config())
}

fn dg(r: &Refactoring) -> &DataGroupDefinition {
    r.data_group.as_ref().expect("a generated data group")
}

// data_group_tcl rendering — every branch of the tmsh emitter.

#[test]
fn data_group_tcl_empty_records_omits_records_block() {
    // No records → no `records { … }` block at all; just the header and a
    // bare `type`. (The `if !dg.records.is_empty()` false arm.)
    let g = DataGroupDefinition {
        name: "empties".to_owned(),
        value_type: "string".to_owned(),
        records: vec![],
    };
    assert_eq!(
        data_group_tcl(&g),
        "ltm data-group internal empties {\n    type string\n}",
    );
}

#[test]
fn data_group_tcl_membership_record_renders_empty_braces() {
    // A membership record (empty value) renders `key { }` on one line — the
    // `value.is_empty()` true arm.
    let g = DataGroupDefinition {
        name: "hosts".to_owned(),
        value_type: "string".to_owned(),
        records: vec![("a.com".to_owned(), String::new())],
    };
    assert_eq!(
        data_group_tcl(&g),
        "ltm data-group internal hosts {\n    records {\n        a.com { }\n    }\n    type string\n}",
    );
}

#[test]
fn data_group_tcl_valued_record_renders_data_line() {
    // A keyed record (non-empty value) renders the 3-line `key {` / `data v`
    // / `}` form — the `value.is_empty()` false arm.
    let g = DataGroupDefinition {
        name: "m".to_owned(),
        value_type: "string".to_owned(),
        records: vec![("GET".to_owned(), "handle_get".to_owned())],
    };
    assert_eq!(
        data_group_tcl(&g),
        "ltm data-group internal m {\n    records {\n        GET {\n            data handle_get\n        }\n    }\n    type string\n}",
    );
}

#[test]
fn data_group_tcl_mixed_membership_and_valued_records() {
    // Both arms in one group, in declared order.
    let g = DataGroupDefinition {
        name: "mix".to_owned(),
        value_type: "integer".to_owned(),
        records: vec![
            ("1".to_owned(), String::new()),
            ("2".to_owned(), "two".to_owned()),
        ],
    };
    assert_eq!(
        data_group_tcl(&g),
        "ltm data-group internal mix {\n    records {\n        1 { }\n        2 {\n            data two\n        }\n    }\n    type integer\n}",
    );
}

// Value-type inference — string / ip / integer, and the mixed fallback.

#[test]
fn infer_ip_type_from_ipv4_and_cidr() {
    crate::common::install_surfaces();
    // All keys parse as IPv4 / IPv4-CIDR → `type ip`.
    // tclsh-proof: N/A — `type ip` and `class match … equals` are BIG-IP
    // runtime constructs; IPv4/CIDR *recognition* here is Rust's
    // `Ipv4Addr` parse, not a tclsh fact.
    let source =
        "if {$a eq \"10.0.0.1\"} {\n    drop\n} elseif {$a eq \"10.0.0.0/8\"} {\n    drop\n}";
    assert_eq!(dg(&if_dg(source, "ips").expect("result")).value_type, "ip");
}

#[test]
fn infer_integer_type_membership() {
    crate::common::install_surfaces();
    // All keys parse as i64 → `type integer`.
    let source = "if {$p eq \"80\"} {\n    drop\n} elseif {$p eq \"443\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "ports").expect("result")).value_type,
        "integer"
    );
}

#[test]
fn infer_string_when_keys_are_mixed_kinds() {
    crate::common::install_surfaces();
    // A mix of an integer and a non-integer/non-ip falls through to
    // `type string` (neither the all-ip nor the all-integer guard holds).
    let source = "if {$x eq \"80\"} {\n    drop\n} elseif {$x eq \"http\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "m").expect("result")).value_type,
        "string"
    );
}

#[test]
fn infer_string_when_one_key_is_negative_int_mixed_with_word() {
    crate::common::install_surfaces();
    // `-5` is a valid i64 but `frob` is not → overall `string`.
    let source = "if {$x eq \"-5\"} {\n    drop\n} elseif {$x eq \"frob\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "m").expect("result")).value_type,
        "string"
    );
}

#[test]
fn infer_integer_type_accepts_negative_ints() {
    crate::common::install_surfaces();
    // Negative integers are still integers.
    let source = "if {$x eq \"-5\"} {\n    drop\n} elseif {$x eq \"7\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "m").expect("result")).value_type,
        "integer"
    );
}

#[test]
fn ipv4_addr_that_is_not_cidr_still_ip() {
    crate::common::install_surfaces();
    // Bare IPv4 (no `/`) takes the `is_ip_address` branch, not the network
    // branch.
    let source = "if {$a eq \"1.2.3.4\"} {\n    drop\n} elseif {$a eq \"5.6.7.8\"} {\n    drop\n}";
    assert_eq!(dg(&if_dg(source, "ip").expect("result")).value_type, "ip");
}

#[test]
fn cidr_with_out_of_range_prefix_is_not_ip() {
    crate::common::install_surfaces();
    // `10.0.0.0/33` has a prefix > 32 → not a valid IPv4 network, so the
    // group degrades to `string` (the `width <= 32` guard fails).
    let source =
        "if {$a eq \"10.0.0.0/33\"} {\n    drop\n} elseif {$a eq \"10.0.0.1\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "ip").expect("result")).value_type,
        "string"
    );
}

#[test]
fn cidr_with_non_numeric_prefix_is_not_ip() {
    crate::common::install_surfaces();
    // `10.0.0.0/foo` — the prefix fails to parse as u32 → not a network.
    let source =
        "if {$a eq \"10.0.0.0/foo\"} {\n    drop\n} elseif {$a eq \"10.0.0.1\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "ip").expect("result")).value_type,
        "string"
    );
}

#[test]
fn ipv6_cidr_over_128_is_not_ip() {
    crate::common::install_surfaces();
    // IPv6 prefix > 128 fails the `width <= 128` guard.
    let source =
        "if {$a eq \"2001:db8::/129\"} {\n    drop\n} elseif {$a eq \"fd00::1\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "ip").expect("result")).value_type,
        "string"
    );
}

#[test]
fn ipv6_cidr_in_range_is_ip() {
    crate::common::install_surfaces();
    // IPv6 network with a valid prefix takes the `Ipv6Addr` + `width <= 128`
    // true arm.
    let source =
        "if {$a eq \"2001:db8::/32\"} {\n    drop\n} elseif {$a eq \"fd00::/8\"} {\n    drop\n}";
    assert_eq!(dg(&if_dg(source, "ip").expect("result")).value_type, "ip");
}

// Data-group name normalisation / resolution.

#[test]
fn empty_dg_name_derives_from_if_target_var() {
    crate::common::install_surfaces();
    // With an empty supplied name, the if-path default descriptor is
    // `"{var}_whitelist"`, normalised.
    let source = "if {$myHost eq \"a\"} {\n    drop\n} elseif {$myHost eq \"b\"} {\n    drop\n}";
    let r = if_dg(source, "").expect("result");
    assert_eq!(dg(&r).name, "myhost_whitelist");
}

#[test]
fn empty_dg_name_derives_from_switch_subject_var() {
    crate::common::install_surfaces();
    // The switch-path default descriptor is `"{subject}_map"`.
    let source = "switch -exact -- $ext {\n    .a { drop }\n    .b { drop }\n    .c { drop }\n}";
    let r = switch_dg(source, "").expect("result");
    assert_eq!(dg(&r).name, "ext_map");
}

#[test]
fn supplied_name_with_special_chars_is_kept_verbatim() {
    crate::common::install_surfaces();
    // A *supplied* (non-empty) name is NOT normalised — `resolve_dg_name`
    // only normalises the generated default. The caller-provided string is
    // used as-is, even with characters tmsh might dislike.
    let source = "if {$h eq \"a\"} {\n    drop\n} elseif {$h eq \"b\"} {\n    drop\n}";
    let r = if_dg(source, "/Common/My-DG").expect("result");
    assert_eq!(dg(&r).name, "/Common/My-DG");
}

#[test]
fn empty_name_from_underscore_only_var_falls_back_to_extracted_dg() {
    crate::common::install_surfaces();
    // A var name of only `_` normalises to empty after trimming underscores,
    // but the descriptor is `"{var}_whitelist"`, so it becomes `whitelist`.
    // The bare `"extracted_dg"` fallback needs the whole descriptor to
    // normalise to empty, which no real variable name produces (a name needs a
    // leading alpha or `_`), so this pins the underscore-collapse path.
    let source = "if {$_ eq \"a\"} {\n    drop\n} elseif {$_ eq \"b\"} {\n    drop\n}";
    let r = if_dg(source, "").expect("result");
    // `_` + `_whitelist` → `_whitelist` → trimmed `whitelist`.
    assert_eq!(dg(&r).name, "whitelist");
}

// if-chain extraction — membership (identical bodies) vs mapping.

#[test]
fn if_membership_with_else_emits_else_branch() {
    crate::common::install_surfaces();
    // Identical bodies + an `else` → `class match` with an `else { … }`
    // arm; the else body is reindented into the new structure.
    // tclsh-proof: N/A — `class match … equals` is BIG-IP-only; the
    // *shape* (if/else) is ordinary Tcl but the predicate is not stock.
    let source = "if {$h eq \"a\"} {\n    pool p\n} elseif {$h eq \"b\"} {\n    pool p\n} else {\n    pool def\n}";
    let r = if_dg(source, "hosts").expect("result");
    let applied = r.try_apply(source).unwrap();
    assert_eq!(
        applied,
        "if { [class match $h equals hosts] } {\n    pool p\n} else {\n    pool def\n}",
    );
    // Membership group → all records have empty values.
    assert!(dg(&r).records.iter().all(|(_, v)| v.is_empty()));
}

#[test]
fn if_membership_without_else_has_no_else_branch() {
    crate::common::install_surfaces();
    // Identical bodies, no else → single-arm `class match`.
    let source = "if {$h eq \"a\"} {\n    pool p\n} elseif {$h eq \"b\"} {\n    pool p\n}";
    let applied = if_dg(source, "hosts")
        .expect("result")
        .try_apply(source)
        .unwrap();
    assert_eq!(
        applied,
        "if { [class match $h equals hosts] } {\n    pool p\n}"
    );
    assert!(!applied.contains("else"));
}

#[test]
fn if_mapping_set_form_uses_class_lookup() {
    crate::common::install_surfaces();
    // Distinct `set proto …` bodies → value-mapping. The replacement is a
    // `set … [class lookup …]` and the group carries keyed records.
    let source = "if {$p eq \"80\"} {\n    set proto http\n} elseif {$p eq \"443\"} {\n    set proto https\n}";
    let r = if_dg(source, "proto_map").expect("result");
    assert_eq!(
        r.try_apply(source).unwrap(),
        "set proto [class lookup $p proto_map]"
    );
    let g = dg(&r);
    assert!(g.records.contains(&("80".to_owned(), "http".to_owned())));
    assert!(g.records.contains(&("443".to_owned(), "https".to_owned())));
    // A value-mapping group is always rendered `type string`.
    assert_eq!(g.value_type, "string");
}

#[test]
fn if_mapping_return_form_uses_return_class_lookup() {
    crate::common::install_surfaces();
    // Distinct `return …` bodies → `return [class lookup …]`.
    let source =
        "if {$p eq \"80\"} {\n    return http\n} elseif {$p eq \"443\"} {\n    return https\n}";
    let r = if_dg(source, "proto_map").expect("result");
    assert_eq!(
        r.try_apply(source).unwrap(),
        "return [class lookup $p proto_map]"
    );
}

#[test]
fn if_or_chain_single_body_membership() {
    crate::common::install_surfaces();
    // `$h eq a || $h eq b || $h eq c` in one condition → membership group of
    // three keys, one body.
    let source = "if {$h eq \"a\" || $h eq \"b\" || $h eq \"c\"} {\n    pool p\n}";
    let r = if_dg(source, "hosts").expect("result");
    assert_eq!(dg(&r).records.len(), 3);
    assert!(
        r.try_apply(source)
            .unwrap()
            .contains("class match $h equals hosts")
    );
}

#[test]
fn if_double_equals_operator_is_parsed() {
    crate::common::install_surfaces();
    // The `==` operator (numeric eq) is recognised by `parse_eq` just like
    // `eq`.
    let source = "if {$x == 1} {\n    drop\n} elseif {$x == 2} {\n    drop\n} elseif {$x == 3} {\n    drop\n}";
    let r = if_dg(source, "nums").expect("result");
    assert_eq!(dg(&r).records.len(), 3);
    assert_eq!(dg(&r).value_type, "integer");
}

#[test]
fn if_value_on_left_var_on_right_is_parsed() {
    crate::common::install_surfaces();
    // The `value OP $var` order (`"a" eq $h`) is handled by the rfind branch.
    let source = "if {\"a\" eq $h} {\n    drop\n} elseif {\"b\" eq $h} {\n    drop\n}";
    let r = if_dg(source, "hosts").expect("result");
    let g = dg(&r);
    assert_eq!(g.records.len(), 2);
    assert!(g.records.contains(&("a".to_owned(), String::new())));
}

// `parse_if_chain`'s `word == "elseif" || word == "then"` skip arm is only
// reached when the loop index lands directly on the keyword. Having parsed a
// condition the loop takes the next word as that arm's body unconditionally,
// so the optional `then` of the stock-Tcl `if {expr} then {body}` form is
// swallowed as the body and the chain mis-parses. The transform then declines
// (or extracts nothing usable) — it never panics or emits a corrupt edit,
// which is what the test below pins.
#[test]
fn if_then_after_first_condition_does_not_produce_broken_extraction() {
    crate::common::install_surfaces();
    let source = "if {$h eq \"a\"} then {\n    drop\n} elseif {$h eq \"b\"} then {\n    drop\n}";
    // The `then` keyword right after the first condition is consumed as the
    // body, so the chain does not cleanly resolve to the 2-key membership
    // group a `then`-less form would. We require only that nothing broken is
    // emitted: either it declines, or any result it does produce is internally
    // consistent (records count matches the keys it parsed).
    if let Some(r) = if_dg(source, "hosts") {
        let g = dg(&r);
        // If it did produce something, every record key must be non-empty and
        // the edit must still be a single well-formed replacement.
        assert!(
            g.records.iter().all(|(k, _)| !k.is_empty()),
            "{:?}",
            g.records
        );
        assert_eq!(r.edits.len(), 1);
    }
}

// if-chain decline (`None`) edges.

#[test]
fn if_single_value_declines() {
    crate::common::install_surfaces();
    // Only one comparison → fewer than 2 values → declined.
    assert!(if_dg("if {$x eq \"a\"} {\n    drop\n}", "n").is_none());
}

#[test]
fn if_not_at_if_command_declines() {
    crate::common::install_surfaces();
    // Cursor on a non-`if` command (predicate filter) → no match.
    assert!(if_dg("puts hi\n", "n").is_none());
}

#[test]
fn if_negated_condition_declines() {
    crate::common::install_surfaces();
    // A negated arm (`!($x eq a)`) sets `negated` → `parse_if_chain`
    // returns None (membership/mapping over a negation is not modelled).
    let source = "if {!($x eq \"a\")} {\n    drop\n} elseif {$x eq \"b\"} {\n    drop\n}";
    assert!(if_dg(source, "n").is_none());
}

#[test]
fn if_mixed_target_vars_declines() {
    crate::common::install_surfaces();
    // Two different subject variables → ambiguous → declined.
    let source = "if {$a eq \"x\"} {\n    drop\n} elseif {$b eq \"y\"} {\n    drop\n}";
    assert!(if_dg(source, "n").is_none());
}

#[test]
fn if_mapping_inconsistent_target_var_declines() {
    crate::common::install_surfaces();
    // Distinct bodies but assigning to *different* variables → the
    // set/return extractor rejects it.
    let source =
        "if {$p eq \"80\"} {\n    set a http\n} elseif {$p eq \"443\"} {\n    set b https\n}";
    assert!(if_dg(source, "n").is_none());
}

#[test]
fn if_mapping_mix_of_set_and_return_declines() {
    crate::common::install_surfaces();
    // One arm `set`, the other `return` → the extractor's use_return guard
    // rejects the mix.
    let source =
        "if {$p eq \"80\"} {\n    set proto http\n} elseif {$p eq \"443\"} {\n    return https\n}";
    assert!(if_dg(source, "n").is_none());
}

#[test]
fn if_mapping_multi_command_body_declines() {
    crate::common::install_surfaces();
    // A distinct body that is not a single set/return (two commands) →
    // `parse_set_or_return` returns None → whole transform declines.
    let source =
        "if {$p eq \"80\"} {\n    set a 1\n    set b 2\n} elseif {$p eq \"443\"} {\n    set c 3\n}";
    assert!(if_dg(source, "n").is_none());
}

// switch extraction — membership, mapping, default handling.

#[test]
fn switch_membership_with_default_emits_else() {
    crate::common::install_surfaces();
    // Identical arm bodies + a `default` → `class match` membership with the
    // default mapped to the `else` arm.
    let source = "switch -exact -- $ext {\n    .jpg { drop }\n    .png { drop }\n    .gif { drop }\n    default { accept }\n}";
    let r = switch_dg(source, "imgs").expect("result");
    let applied = r.try_apply(source).unwrap();
    assert!(
        applied.contains("class match $ext equals imgs"),
        "{applied}"
    );
    assert!(applied.contains("} else {"), "{applied}");
    assert!(applied.contains("accept"), "{applied}");
    assert_eq!(dg(&r).records.len(), 3);
}

#[test]
fn switch_mapping_with_default_set_form() {
    crate::common::install_surfaces();
    // Distinct `set` bodies + default → if/else `class match`+`class lookup`
    // with the default value in the else arm.
    let source = "switch -exact -- $m {\n    GET { set h hg }\n    POST { set h hp }\n    PUT { set h hu }\n    default { set h hd }\n}";
    let r = switch_dg(source, "hmap").expect("result");
    let applied = r.try_apply(source).unwrap();
    assert!(
        applied.contains("if { [class match $m equals hmap] }"),
        "{applied}"
    );
    assert!(
        applied.contains("set h [class lookup $m hmap]"),
        "{applied}"
    );
    assert!(applied.contains("set h hd"), "{applied}");
}

#[test]
fn switch_mapping_with_default_return_form() {
    crate::common::install_surfaces();
    // Distinct `return` bodies + default → if/else with `return`.
    let source = "switch -exact -- $m {\n    GET { return hg }\n    POST { return hp }\n    PUT { return hu }\n    default { return hd }\n}";
    let r = switch_dg(source, "hmap").expect("result");
    let applied = r.try_apply(source).unwrap();
    assert!(
        applied.contains("return [class lookup $m hmap]"),
        "{applied}"
    );
    assert!(applied.contains("return hd"), "{applied}");
}

#[test]
fn switch_mapping_no_default_set_form() {
    crate::common::install_surfaces();
    // Distinct `set` bodies, no default → bare `set … [class lookup …]`.
    let source = "switch -exact -- $m {\n    GET { set h hg }\n    POST { set h hp }\n    PUT { set h hu }\n}";
    let r = switch_dg(source, "hmap").expect("result");
    assert_eq!(r.try_apply(source).unwrap(), "set h [class lookup $m hmap]");
}

#[test]
fn switch_mapping_no_default_return_form() {
    crate::common::install_surfaces();
    // Distinct `return` bodies, no default → bare `return [class lookup …]`.
    let source = "switch -exact -- $m {\n    GET { return hg }\n    POST { return hp }\n    PUT { return hu }\n}";
    let r = switch_dg(source, "hmap").expect("result");
    assert_eq!(
        r.try_apply(source).unwrap(),
        "return [class lookup $m hmap]"
    );
}

#[test]
fn switch_membership_no_default_no_else() {
    crate::common::install_surfaces();
    // Identical bodies, no default → single-arm `class match` (no else).
    let source = "switch -exact -- $e {\n    .a { drop }\n    .b { drop }\n    .c { drop }\n}";
    let applied = switch_dg(source, "x")
        .expect("result")
        .try_apply(source)
        .unwrap();
    assert!(applied.contains("class match $e equals x"), "{applied}");
    assert!(!applied.contains("else"), "{applied}");
}

// switch decline edges.

#[test]
fn switch_fewer_than_three_arms_declines() {
    crate::common::install_surfaces();
    // Only two arms → below the 3-arm threshold → declined.
    let source = "switch -exact -- $e {\n    .a { drop }\n    .b { drop }\n}";
    assert!(switch_dg(source, "x").is_none());
}

#[test]
fn switch_glob_mode_declines() {
    crate::common::install_surfaces();
    // The selected case descriptor reports glob mode, so exact advice declines.
    let source = "switch -glob -- $e {\n    a* { drop }\n    b* { drop }\n    c* { drop }\n}";
    assert!(switch_dg(source, "x").is_none());
}

#[test]
fn switch_fallthrough_dash_body_declines() {
    crate::common::install_surfaces();
    // A `-` fall-through body cannot be mapped to a data-group → declined.
    let source =
        "switch -exact -- $e {\n    .a { drop }\n    .b -\n    .c { drop }\n    .d { drop }\n}";
    assert!(switch_dg(source, "x").is_none());
}

#[test]
fn switch_non_var_subject_declines() {
    crate::common::install_surfaces();
    // A literal (non-`$var`) subject has no variable name → declined.
    let source = "switch -exact -- literal {\n    .a { drop }\n    .b { drop }\n    .c { drop }\n}";
    assert!(switch_dg(source, "x").is_none());
}

#[test]
fn switch_default_only_leaves_too_few_regular_arms() {
    crate::common::install_surfaces();
    // Two regular arms plus a `default` leave fewer than 3 regular arms.
    let source =
        "switch -exact -- $e {\n    .a { drop }\n    .b { drop }\n    default { accept }\n}";
    assert!(switch_dg(source, "x").is_none());
}

#[test]
fn switch_mapping_inconsistent_bodies_declines() {
    crate::common::install_surfaces();
    // Distinct bodies that aren't uniform set/return (a bare command) →
    // `switch_mapping_extraction` returns None.
    let source = "switch -exact -- $e {\n    .a { drop }\n    .b { accept }\n    .c { log x }\n}";
    assert!(switch_dg(source, "x").is_none());
}

// Unified dispatch + nested bodies.

#[test]
fn unified_dispatch_prefers_if_then_switch() {
    crate::common::install_surfaces();
    // `extract_to_datagroup` tries the if-path first, then switch. An `if`
    // chain at the cursor resolves via the if branch.
    let source = "if {$h eq \"a\"} {\n    drop\n} elseif {$h eq \"b\"} {\n    drop\n} elseif {$h eq \"c\"} {\n    drop\n}";
    assert!(any_dg(source, "x").is_some());
}

#[test]
fn unified_dispatch_falls_through_to_switch() {
    crate::common::install_surfaces();
    // No `if` at the cursor, but a `switch` is → resolves via the switch
    // branch (the `or_else`).
    let source =
        "switch -exact -- $u {\n    /a { set p ap }\n    /b { set p bp }\n    /c { set p cp }\n}";
    assert!(any_dg(source, "x").is_some());
}

#[test]
fn unified_dispatch_none_when_neither_matches() {
    crate::common::install_surfaces();
    // Neither an if-chain nor a switch → None from both arms.
    assert!(any_dg("set x 1\n", "x").is_none());
}

#[test]
fn nested_if_inside_when_body_resolves_at_cursor() {
    crate::common::install_surfaces();
    // The cursor inside a `when` body still reaches the inner `if` via
    // `find_command_at`'s body recursion.
    let source = "when HTTP_REQUEST {\n    if {$h eq \"a\"} {\n        drop\n    } elseif {$h eq \"b\"} {\n        drop\n    } elseif {$h eq \"c\"} {\n        drop\n    }\n}";
    let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
    let r = if_dg_at(source, cursor, "").expect("nested if result");
    assert_eq!(dg(&r).records.len(), 3);
}

// Refactoring metadata — title, kind, edit span.

#[test]
fn refactoring_title_and_kind() {
    // The title embeds the resolved name and inferred type; the kind is the
    // extract action.
    use tcl_lsp_core::code_actions::ActionKind;
    crate::common::install_surfaces();
    let source = "if {$p eq \"80\"} {\n    drop\n} elseif {$p eq \"443\"} {\n    drop\n}";
    let r = if_dg(source, "ports").expect("result");
    assert_eq!(r.title, "Extract to data-group 'ports' (integer)");
    assert_eq!(r.kind, ActionKind::RefactorExtract);
    assert_eq!(r.edits.len(), 1);
}

// Residual-branch coverage — value-type inference edges, var-name parsing,
// or-chain parsing, and arm-body extraction corners.

#[test]
fn cidr_with_non_ip_address_part_is_not_ip() {
    crate::common::install_surfaces();
    // `host/24` — the address part is neither IPv4 nor IPv6, so the
    // `is_ip_network` address-family check falls through to its final `false`
    // arm. The group degrades to `string`.
    let source = "if {$a eq \"host/24\"} {\n    drop\n} elseif {$a eq \"10.0.0.1\"} {\n    drop\n}";
    assert_eq!(
        dg(&if_dg(source, "x").expect("result")).value_type,
        "string"
    );
}

#[test]
fn switch_subject_braced_var_form_resolves() {
    crate::common::install_surfaces();
    // The shared scanner retains one complete braced variable substitution.
    let source = "switch -exact -- ${ext} {\n    .a { drop }\n    .b { drop }\n    .c { drop }\n}";
    let r = switch_dg(source, "").expect("result");
    assert_eq!(dg(&r).name, "ext_map");
}

#[test]
fn switch_subject_bare_dollar_var_resolves() {
    crate::common::install_surfaces();
    // The shared selected grammar retains the complete bare substitution.
    let source =
        "switch -exact -- $method {\n    GET { drop }\n    POST { drop }\n    PUT { drop }\n}";
    let r = switch_dg(source, "").expect("result");
    assert_eq!(dg(&r).name, "method_map");
}

#[test]
fn switch_subject_var_starting_with_underscore_resolves() {
    crate::common::install_surfaces();
    // The shared selected grammar includes the leading underscore in the root.
    let source = "switch -exact -- $_x {\n    GET { drop }\n    POST { drop }\n    PUT { drop }\n}";
    let r = switch_dg(source, "dgname").expect("result");
    assert_eq!(dg(&r).records.len(), 3);
}

#[test]
fn or_chain_with_invalid_var_word_declines() {
    crate::common::install_surfaces();
    // The shared selected reference owner classifies `$a(k)` as an element,
    // so the scalar subject projection declines both OR and ladder shapes.
    let source = "if {$a(k) eq \"x\" || $a(k) eq \"y\"} {\n    drop\n}";
    assert!(if_dg(source, "x").is_none());
}

#[test]
fn or_chain_negated_part_declines() {
    crate::common::install_surfaces();
    // A negated disjunct (`!($h eq a)`) makes `try_or_chain` bail at its
    // `if negated { return None }` guard. With only the OR-form present and
    // no elseif ladder, the whole transform declines.
    let source = "if {!($h eq \"a\") || $h eq \"b\"} {\n    drop\n}";
    assert!(if_dg(source, "x").is_none());
}

#[test]
fn or_chain_mixed_vars_declines() {
    crate::common::install_surfaces();
    // `$a eq x || $b eq y` — different subject vars in the disjunction →
    // `try_or_chain` returns None.
    let source = "if {$a eq \"x\" || $b eq \"y\"} {\n    drop\n}";
    assert!(if_dg(source, "x").is_none());
}

#[test]
fn switch_default_mismatched_var_declines_rather_than_emitting_lossy_edit() {
    crate::common::install_surfaces();
    // The default IS a `set` but to a *different* variable than the mapping
    // target → `extract_single_value`'s `var == target_var` guard fails. Such a
    // default cannot be represented as the `else` *value* without changing
    // semantics: `default { set other zzz }` would otherwise become
    // `set h { set other zzz }`, assigning the literal string `set other zzz`
    // instead of *running* the command the original default ran. A refactoring
    // must preserve behaviour, so the extraction declines (returns `None`)
    // rather than emit a lossy edit; the user keeps the original switch.
    let source = "switch -exact -- $m {\n    GET { set h hg }\n    POST { set h hp }\n    PUT { set h hu }\n    default { set other zzz }\n}";
    assert!(
        switch_dg(source, "hmap").is_none(),
        "a switch whose default maps a different variable must not be \
         refactored to a data group (the default is not a value mapping)"
    );
}

#[test]
fn switch_default_return_form_mismatch_declines() {
    crate::common::install_surfaces();
    // Mapping arms use `return`, but the default uses `set x q` → a form
    // mismatch. The original default runs `set x q` (returning "q" with the
    // side effect of setting x); that cannot be re-expressed as a single
    // `return {value}` without losing the side effect or the dynamic result, so
    // the extraction declines rather than emit `return { set x q }` (which would
    // return the literal string "set x q").
    let source = "switch -exact -- $m {\n    GET { return hg }\n    POST { return hp }\n    PUT { return hu }\n    default { set x q }\n}";
    assert!(
        switch_dg(source, "hmap").is_none(),
        "a return-mapping switch with a `set` default must not be refactored"
    );
}

#[test]
fn switch_default_bare_quoted_word_declines() {
    crate::common::install_surfaces();
    // A default arm body that is a bare double-quoted word (`default
    // { "fallthrough" }`) is not a value mapping: as a switch body it would
    // *run* `"fallthrough"` as a command (which errors), so it is neither a
    // `set h …` nor a `return …`. It cannot be represented as the `else` value
    // without changing semantics, so the extraction declines rather than emit
    // `set h { "fallthrough" }` (which would assign the literal string).
    let source = "switch -exact -- $m {\n    GET { set h hg }\n    POST { set h hp }\n    PUT { set h hu }\n    default { \"fallthrough\" }\n}";
    assert!(
        switch_dg(source, "hmap").is_none(),
        "a non-value default (bare quoted word) must not be refactored"
    );
}

#[test]
fn if_chain_trailing_condition_without_body_declines() {
    crate::common::install_surfaces();
    // An `elseif` whose condition is the *last* word (no following body) hits
    // `parse_if_chain`'s `i + 1 >= texts.len()` guard → None. Build it by
    // making the final word a dangling condition with no body word.
    // `if {$h eq a} {b1} elseif {$h eq c}` — the trailing `elseif {$h eq c}`
    // has no body.
    let source =
        "if {$h eq \"a\"} {\n    drop\n} elseif {$h eq \"b\"} {\n    drop\n} elseif {$h eq \"c\"}";
    assert!(if_dg(source, "x").is_none());
}

#[test]
fn original_switch_subject_keeps_complete_scalar_spelling() {
    crate::common::install_surfaces();
    // Implementation contract: naming.refactor.original-datagroup-variable-subject
    // docs/design/analysis/name-resolution-proofs/original-datagroup-variable-subject.md
    for subject in [
        "${café}",
        "${a b}",
        "\"${a b}\"",
        "${literal$name}",
        r"${a\b}",
        "${a(}",
        "${a(k)tail}",
    ] {
        let source =
            format!("switch -exact -- {subject} {{GET {{drop}} POST {{drop}} PUT {{drop}}}}");
        let result = switch_dg(&source, "subjects").expect("genuine scalar subject");
        assert_eq!(dg(&result).records.len(), 3);
        assert!(
            result.edits[0]
                .new_text
                .contains(&format!("class match {subject} equals subjects")),
            "{subject}"
        );
    }
    let source =
        r"switch -exact -- ${a b} {GET {set out one} POST {set out two} PUT {set out three}}";
    let result = switch_dg(source, "subjects").expect("scalar mapping");
    assert!(
        result.edits[0]
            .new_text
            .contains("class lookup ${a b} subjects")
    );
}

#[test]
fn original_switch_subject_declines_data_compounds_and_arrays() {
    crate::common::install_surfaces();
    // Implementation contract: naming.refactor.original-datagroup-variable-subject
    // docs/design/analysis/name-resolution-proofs/original-datagroup-variable-subject.md
    for subject in [
        "{$x}",
        "{${x}}",
        r"\$x",
        "$x-tail",
        "\"prefix$x\"",
        "[get]",
        "$a(k)",
        "${a(k)}",
        "$café",
    ] {
        let source =
            format!("switch -exact -- {subject} {{GET {{drop}} POST {{drop}} PUT {{drop}}}}");
        assert!(switch_dg(&source, "subjects").is_none(), "{subject}");
    }
    assert!(switch_dg("switch -exact -- ${unterminated", "subjects").is_none());
}

#[test]
fn original_switch_subject_uses_supplied_brace_grammar_and_complete_generated_source() {
    crate::common::install_surfaces();
    // Implementation contract: naming.refactor.original-datagroup-variable-subject
    // docs/design/analysis/name-resolution-proofs/original-datagroup-variable-subject.md
    // This is explicit source authoring with an iRules emission store and a
    // supplied lexical grammar; it does not describe an F5 runtime release.
    let nested = "switch -exact -- ${a{b}c} {GET {drop} POST {drop} PUT {drop}}";
    assert!(switch_dg(nested, "subjects").is_none());
    let grammar =
        LexerConfig::from_grammar(tcl_registry::model::resolve_environment("tcl9.0").grammar());
    let result = extract_to_datagroup_from_switch(
        nested,
        0,
        "subjects",
        reg().facts(),
        &LineIndex::new(nested),
        grammar,
    )
    .expect("nested braced scalar under its selected grammar");
    assert!(
        result.edits[0]
            .new_text
            .contains("class match ${a{b}c} equals subjects")
    );
    // First-close `${a{b}` is one scalar in the original command but its
    // unmatched inner brace cannot enter the proposed outer braced expression.
    let unbalanced = "switch -exact -- ${a{b} {GET {drop} POST {drop} PUT {drop}}";
    assert!(switch_dg(unbalanced, "subjects").is_none());
}
