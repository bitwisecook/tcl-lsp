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

//! Moved from `tcl-unit/src/uri_split.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_registry::CommandRegistry;
use tcl_unit::compilation_unit::CompilationUnit;
use tcl_unit::taint::TaintWarning;
use tcl_unit::uri_split::*;

fn registry() -> CommandRegistry {
    let mut r = CommandRegistry::build_default();
    r.load_irules();
    r
}

/// Run the IRULE3103 pass over `source` under the iRules dialect.
fn warnings_for(source: &str) -> Vec<TaintWarning> {
    warnings_for_dialect(source, Some(tcl_dialect::DialectProfile::irules()))
}

fn warnings_for_dialect(
    source: &str,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<TaintWarning> {
    // The unit an iRules document builds: the profile's own command
    // world, and a fixture that declares no handler as the body of one
    // (only `when`, `proc`, `priority` and `timing` are legal at the top
    // level of an iRule).
    let r = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let source = if source.contains("when ") {
        source.to_owned()
    } else {
        format!("when HTTP_REQUEST {{\n{source}\n}}")
    };
    let cu = CompilationUnit::build_for(&source, r.facts(), false);
    let mut out: Vec<TaintWarning> = Vec::new();
    for fu in cu.analysable_functions() {
        out.extend(find_uri_split_suggestions(fu, &cu, r.facts(), dialect));
    }
    out
}

#[test]
fn ambiguous_operand_clean() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] contains "something" } { log local0. x }"#);
    assert_eq!(ws.len(), 0, "got {ws:?}");
}

#[test]
fn conditional_uri_merged_with_livein_does_not_fire() {
    crate::install_surfaces();
    // `uri` is `[HTTP::uri]` only on one branch; on the other it keeps its
    // parameter (live-in, version-0) value. The phi merge is therefore NOT
    // provably a single URI getter, so IRULE3103 must NOT fire — dropping
    // the version-0 operand would mis-attribute it to HTTP::uri.
    let ws = warnings_for(
        r#"proc handle {uri flag} {
if {$flag} {
    set uri [HTTP::uri]
}
set parts [split $uri "?"]
}"#,
    );
    assert_eq!(
        ws.len(),
        0,
        "no IRULE3103 for a live-in-merged value, got {ws:?}"
    );
}

#[test]
fn contains_equals_query_fires() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] contains "user=test" } { log local0. x }"#);
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::query"));
}

#[test]
fn contains_query_param_fires() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] contains "&key=" } { log local0. x }"#);
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::query"));
}

/// `walk_expr` recurses once per
/// `ExprNode` level, so it needs a depth cap. A tree built
/// directly is unbounded (the Pratt parser caps its own output at 256)
/// and empirically overflowed the native stack (SIGABRT) in the low
/// thousands of levels on a 2 MiB thread. 3000 is past that crash range
/// and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that it returns
/// at all.
#[test]
fn deeply_nested_walk_expr_survives() {
    crate::install_surfaces();
    // A condition nested far past any recursion budget still analyses
    // without overflowing the stack.
    let condition = format!("{}[HTTP::uri] starts_with \"/api\"", "!".repeat(3000));
    let _ = warnings_for(&format!("if {{ {condition} }} {{ log local0. x }}"));
}

#[test]
fn each_operand_of_a_compound_condition_is_reported() {
    crate::install_surfaces();
    let source = r#"if { [HTTP::uri] starts_with "/api" || [HTTP::uri] starts_with "/api" } { log local0. x }"#;
    let ws = warnings_for(source);
    assert_eq!(ws.len(), 2, "got {ws:?}");
    assert_ne!(ws[0].span, ws[1].span);
}

#[test]
fn ends_with_extension_fires() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] ends_with ".html" } { log local0. x }"#);
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
}

#[test]
fn glob_question_mark_is_wildcard_not_query() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set m [string match "/api/??" $uri]"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
}

#[test]
fn matches_glob_path_fires() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] matches_glob "/api/*" } { log local0. x }"#);
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
}

#[test]
fn matches_glob_query_fires() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] matches_glob "*&key=*" } { log local0. x }"#);
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::query"));
}

#[test]
fn non_uri_expression_clean() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set p [HTTP::path]
if { $p starts_with "/api" } { log local0. x }"#,
    );
    assert_eq!(ws.len(), 0, "got {ws:?}");
}

#[test]
fn split_http_path_clean() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set p [HTTP::path]
set parts [split $p "?"]"#,
    );
    assert_eq!(ws.len(), 0, "expected clean, got {ws:?}");
}

#[test]
fn split_inline_command_substitution_fires() {
    crate::install_surfaces();
    let ws = warnings_for(r#"set parts [split [HTTP::uri] "?"]"#);
    assert_eq!(ws.len(), 1);
}

/// Regression for the AssignValue-side namespace-qualified-split
/// gap: `[::split …]` inside a `set`
/// must fire IRULE3103 the same way `[split …]` does. The Call
/// branch already accepted both forms; the `AssignValue` branch
/// wrongly required the bare name.
#[test]
fn split_namespace_qualified_in_command_substitution_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set parts [::split $uri "?"]"#,
    );
    assert_eq!(ws.len(), 1, "expected one IRULE3103, got {ws:?}");
    assert_eq!(ws[0].code, DiagCode::Irule3103);
}

#[test]
fn split_non_uri_clean() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set x "foo?bar"
set parts [split $x "?"]"#,
    );
    assert_eq!(ws.len(), 0, "expected clean, got {ws:?}");
}

#[test]
fn split_through_copy_propagation_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set copy $uri
set parts [split $copy "?"]"#,
    );
    assert_eq!(ws.len(), 1);
}

#[test]
fn split_under_no_dialect_clean() {
    crate::install_surfaces();
    let ws = warnings_for_dialect(
        r#"set uri [HTTP::uri]
set parts [split $uri "?"]"#,
        None,
    );
    assert_eq!(ws, [] as [tcl_unit::taint::TaintWarning; 0]);
}

#[test]
fn split_under_tcl_dialect_clean() {
    crate::install_surfaces();
    let ws = warnings_for_dialect(
        r#"set x "foo"
set parts [split $x "?"]"#,
        Some(tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile()),
    );
    assert_eq!(ws, [] as [tcl_unit::taint::TaintWarning; 0]);
}

#[test]
fn split_uri_on_ampersand_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set parts [split $uri "&"]"#,
    );
    assert_eq!(ws.len(), 1);
    assert!(ws[0].message.contains("HTTP::query"));
}

#[test]
fn split_uri_on_question_and_ampersand_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set parts [split $uri "?&"]"#,
    );
    assert_eq!(ws.len(), 1);
    assert!(ws[0].message.contains("HTTP::path"));
    assert!(ws[0].message.contains("HTTP::query"));
}

#[test]
fn split_uri_on_question_mark_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set parts [split $uri "?"]"#,
    );
    assert_eq!(ws.len(), 1, "expected one IRULE3103, got {ws:?}");
    assert_eq!(ws[0].code, DiagCode::Irule3103);
    assert!(ws[0].message.contains("HTTP::path"));
    assert!(ws[0].message.contains("HTTP::query"));
}

#[test]
fn split_uri_on_slash_clean() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set parts [split $uri "/"]"#,
    );
    assert_eq!(ws.len(), 0, "expected clean, got {ws:?}");
}

#[test]
fn split_uri_setter_form_clean() {
    crate::install_surfaces();
    // `HTTP::uri /new` is the setter form, not a getter origin.
    let ws = warnings_for(
        r#"HTTP::uri "/new"
set parts [split [HTTP::uri /path] "?"]"#,
    );
    assert_eq!(ws.len(), 0, "expected clean, got {ws:?}");
}

/// A quoted operand substitutes, so `"/api$v"` is not the literal the
/// classification reads; the hint declines it (#2227, found in review).
#[test]
fn starts_with_a_substituting_operand_is_not_read_as_a_literal() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] starts_with "/api$v" } { log local0. x }"#);
    assert_eq!(ws.len(), 0, "got {ws:?}");
    let ws = warnings_for(r"if { [HTTP::uri] starts_with {/api} } { log local0. x }");
    assert_eq!(ws.len(), 1, "a braced operand is still literal: {ws:?}");
}

#[test]
fn starts_with_path_pattern_fires_inline() {
    crate::install_surfaces();
    let ws = warnings_for(r#"if { [HTTP::uri] starts_with "/api" } { log local0. x }"#);
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
    assert!(ws[0].message.contains("starts_with"));
}

#[test]
fn starts_with_path_pattern_fires_via_variable() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
if { $uri starts_with "/api" } { log local0. x }"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
}

#[test]
fn string_first_query_separator_presence_is_not_decomposition() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
if { [string first "?" $uri] >= 0 } { log local0. x }
if { -1 == [string first {?} $uri] } { log local0. x }
if { [string first {?} $uri] != -1 } { log local0. x }"#,
    );
    assert_eq!(ws, [], "a separator test needs the raw URI");
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set afterSeparator [expr { [string first "?" $uri] + 1 }]"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("an explicit empty query"));
}

#[test]
fn string_first_question_mark_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set pos [string first "?" $uri]"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    let msg = &ws[0].message;
    assert!(
        msg.contains("HTTP::path") || msg.contains("HTTP::query"),
        "expected HTTP::path/HTTP::query in {msg:?}",
    );
}

#[test]
fn string_match_ambiguous_pattern_clean() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set m [string match "*something*" $uri]"#,
    );
    assert_eq!(ws.len(), 0, "got {ws:?}");
}

/// Regression (dialect-blind `parse_command_substitution` shim removal):
/// the `[…]` value of a `set` is re-read here, and that re-read must use
/// the *document's* grammar, not the plain-Tcl default.
///
/// Under the iRules grammar a word that started with `{` ends at its
/// closing brace and the next character begins a new word, so
/// `{/api/*}{x}` is **two** words: the `string match` pattern is
/// `{/api/*}` and the *input* word is the literal `{x}` — nothing traces
/// back to `HTTP::uri`, so no IRULE3103 is due. Read under the default
/// grammar it is one word, `$uri` lands in the input position, and the
/// check reports a suggestion the document never justifies.
#[test]
fn string_match_assignment_reads_words_under_the_document_grammar() {
    crate::install_surfaces();
    let ws = warnings_for(
        r"set uri [HTTP::uri]
set m [string match {/api/*}{x} $uri]",
    );
    assert_eq!(
        ws.len(),
        0,
        "the `}}{{` word break leaves `$uri` out of the input position, got {ws:?}"
    );
    // Control: the same call with a single pattern word does fire, so the
    // silence above is the word split, not a dead check.
    let control = warnings_for(
        r"set uri [HTTP::uri]
set m [string match {/api/*} $uri]",
    );
    assert_eq!(
        control.len(),
        1,
        "control expected one IRULE3103, got {control:?}"
    );
}

#[test]
fn string_match_in_if_condition_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
if { [string match "/static/*" $uri] } { log local0. x }"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
}

/// Sibling regression: `[::string match …]` inside a `set` must
/// also fire. Same gap shape as the split case.
#[test]
fn string_match_namespace_qualified_in_command_substitution_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set m [::string match "/api/*" $uri]"#,
    );
    assert_eq!(ws.len(), 1, "expected one IRULE3103, got {ws:?}");
    assert_eq!(ws[0].code, DiagCode::Irule3103);
    assert!(ws[0].message.contains("HTTP::path"));
}

#[test]
fn string_match_non_uri_clean() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set p [HTTP::path]
set m [string match "/api/*" $p]"#,
    );
    assert_eq!(ws.len(), 0, "got {ws:?}");
}

#[test]
fn string_match_path_pattern_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set m [string match "/api/*" $uri]"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::path"));
}

#[test]
fn string_match_query_pattern_fires() {
    crate::install_surfaces();
    let ws = warnings_for(
        r#"set uri [HTTP::uri]
set m [string match "*&key=*" $uri]"#,
    );
    assert_eq!(ws.len(), 1, "got {ws:?}");
    assert!(ws[0].message.contains("HTTP::query"));
}

#[test]
fn uri_families_empty_under_tcl_dialect() {
    crate::install_surfaces();
    // Plain Tcl registry — no iRules commands loaded.
    let r = CommandRegistry::build_default();
    assert_eq!(uri_families(r.facts()).len(), 0);
}

#[test]
fn uri_families_includes_http() {
    crate::install_surfaces();
    let r = registry();
    let families = uri_families(r.facts());
    let http = families.get("HTTP::uri").expect("HTTP::uri family");
    assert_eq!(http.0.as_deref(), Some("HTTP::path"));
    assert_eq!(http.1.as_deref(), Some("HTTP::query"));
}

#[test]
fn uri_provenance_declines_shadowed_getters_and_unavailable_alias_installers() {
    crate::install_surfaces();
    for source in [
        "proc split {args} {return IGNORED}\nset uri [HTTP::uri]\nset parts [split $uri {?}]",
        "proc HTTP::uri {args} {return /arbitrary}\nset uri [HTTP::uri]\nset parts [split $uri {?}]",
    ] {
        assert!(
            warnings_for(source).is_empty(),
            "shadowed operation: {source}"
        );
    }
    let source = "interp alias {} parts {} split\nset uri [HTTP::uri]\nset result [parts $uri {?}]";
    assert!(
        warnings_for(source).is_empty(),
        "the F5 surface does not provide interp; no alias was proved: {source}"
    );
}
