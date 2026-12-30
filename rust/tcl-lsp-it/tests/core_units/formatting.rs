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

#[path = "../common/formatting.rs"]
mod formatting_host;

mod engine_boundaries;

use formatting_host::analyse_for_formatting;
use tcl_ide_format::formatting::{FormatterConfig, format_tcl};
use tcl_registry::CommandRegistry;

fn profile_of(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
}
fn fmt(src: &str) -> String {
    format_tcl(
        src,
        &FormatterConfig::default(),
        CommandRegistry::build_default().facts(),
        analyse_for_formatting,
    )
}
fn fmt_with(src: &str, config: &FormatterConfig) -> String {
    format_tcl(
        src,
        config,
        CommandRegistry::build_default().facts(),
        analyse_for_formatting,
    )
}
fn fmt_dialect(src: &str, dialect: &'static tcl_dialect::DialectProfile) -> String {
    format_tcl(
        src,
        &FormatterConfig::for_profile(dialect),
        tcl_catalogue::registry_for_dialect_profile(dialect).facts(),
        analyse_for_formatting,
    )
}
fn check(input: &str, expected: &str) {
    let got = fmt(input);
    assert_eq!(
        got, expected,
        "\ninput: {input:?}\ngot: {got:?}\nexpected: {expected:?}"
    );
}

fn body_was_expanded(src: &str) -> bool {
    fmt(src).contains("{\n    puts a\n}")
}

fn case_list_action_was_expanded(formatted: &str, marker: &str) -> bool {
    formatted.contains(&format!("{{\n        puts {marker}\n    }}"))
}

#[test]
fn original_formatter_range_uses_the_selected_script_prologue_purpose() {
    super::install_surfaces();
    // naming.editor.original-source-whitespace-geometry
    // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = FormatterConfig::for_profile(profile);
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let source = "set x 0\n\u{feff}puts    1\n";
    let edits = tcl_ide_format::formatting::range_formatting(
        source,
        tcl_ide_model::positions::LspRange {
            start_line: 1,
            start_character: 0,
            end_line: 1,
            end_character: 20,
        },
        &config,
        context.commands().facts(),
        analyse_for_formatting,
    );
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].new_text, "\u{feff}puts 1\n");
}

#[test]
fn original_source_formatting_uses_effective_roles_without_widening_captured_operands() {
    super::install_surfaces();
    let profile = profile_of("tcl8.6");
    let registry = tcl_registry::model::ingress::context_for_profile(profile);
    let config = FormatterConfig::for_profile(profile);
    let source = "interp alias {} branch {} if 1\nbranch {puts    selected}\n";
    let result = format_tcl(
        source,
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert!(
        result.contains("branch {\n    puts selected\n}"),
        "{result}"
    );
    let source = "proc branch {args} {}\nbranch {puts    data}\n";
    let result = format_tcl(
        source,
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert!(result.contains("branch {puts    data}"), "{result}");
    let source = "for {set i 0} {$i < 2} {incr i} {puts    selected}\n";
    let result = format_tcl(
        source,
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert!(
        result.starts_with("for {set i 0} {$i < 2} {incr i} {\n"),
        "{result}"
    );
    assert!(result.contains("    puts selected"), "{result}");
}

#[test]
fn original_source_formatting_braces_only_a_retained_literal_equivalence() {
    super::install_surfaces();
    let profile = profile_of("tcl8.6");
    let registry = tcl_registry::model::ingress::context_for_profile(profile);
    let config = FormatterConfig {
        enforce_braced_expr: true,
        ..FormatterConfig::for_profile(profile)
    };
    let literal = format_tcl(
        "expr \"1 + 2\"\n",
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert_eq!(literal, "expr {1 + 2}\n");
    let dynamic = format_tcl(
        "expr $value\n",
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert_eq!(dynamic, "expr $value\n");
    let shadowed = format_tcl(
        "proc expr {args} {}\nexpr \"1 + 2\"\n",
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert!(shadowed.ends_with("expr \"1 + 2\"\n"), "{shadowed}");
}

#[test]
fn deeply_nested_if_survives_formatting() {
    // Implementation contract: naming.editor.original-source-formatting-budget
    // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting-budget.md
    const DEPTH: usize = 2000;
    super::install_surfaces();
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("set done 1\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    let _ = fmt(&src);
}

#[test]
fn formatting_budget_preserves_complete_source_before_analysis() {
    super::install_surfaces();
    // Implementation contract: naming.editor.original-source-formatting-budget
    // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting-budget.md
    let source = format!(
        "set value {{{}}}\r\n",
        "{".repeat(128) + "opaque  " + &"}".repeat(128)
    );
    let config = FormatterConfig {
        ensure_final_newline: true,
        trim_trailing_whitespace: true,
        ..FormatterConfig::default()
    };
    let registry = CommandRegistry::build_default();
    let formatted = format_tcl(&source, &config, registry.facts(), |_, _| {
        panic!("over-budget input reached the analysis host")
    });
    assert_eq!(formatted, source);
}

#[test]
fn moderately_nested_if_still_formats() {
    super::install_surfaces();
    let src = "if {1} {\nif {2} {\nset x 1\n}\n}\n";
    let out = fmt(src);
    assert!(out.contains("set x 1"), "{out:?}");
}

#[test]
fn min_body_commands_keeps_single_command_body_inline() {
    super::install_surfaces();
    // With expansion on but the threshold at 2, a
    // one-command body stays inline while a two-command body expands.
    // `catch` has an inline-able body (not NEVER_INLINE_BODY), so it
    // exercises the `expand_single_line_bodies` path.
    let config = FormatterConfig {
        expand_single_line_bodies: true,
        min_body_commands_for_expansion: 2,
        ..FormatterConfig::default()
    };
    let one = fmt_with("catch { puts hi }\n", &config);
    assert!(
        one.contains("{ puts hi }") && !one.contains("puts hi\n"),
        "single-command body should stay inline: {one:?}"
    );
    let two = fmt_with("catch { puts a; puts b }\n", &config);
    assert!(
        two.contains("puts a\n") && two.contains("puts b\n"),
        "two-command body should expand: {two:?}"
    );
}

#[test]
fn enforce_braced_expr_braces_expr_and_conditions() {
    super::install_surfaces();
    // `enforceBracedExpr` braces bare expressions.
    let config = FormatterConfig {
        enforce_braced_expr: true,
        ..FormatterConfig::default()
    };
    // `expr` concatenates its whole argument tail into one expression, so
    // the entire tail is braced (not just arg 0, which would corrupt it).
    assert_eq!(
        fmt_with("expr $a + $b\n", &config),
        "expr {$a + $b}\n",
        "expr tail must be braced as one group"
    );
    // A single-argument condition (bounded expr) is braced in place.
    assert_eq!(
        fmt_with("while $x {\n    incr y\n}\n", &config),
        "while {$x} {\n    incr y\n}\n"
    );
    // Already-braced expressions are left unchanged (idempotent).
    assert_eq!(fmt_with("expr {$a + $b}\n", &config), "expr {$a + $b}\n");
    assert_eq!(
        fmt_with("if {$x} {\n    puts hi\n}\n", &config),
        "if {$x} {\n    puts hi\n}\n"
    );
}

#[test]
fn align_comments_to_code_toggles_reindentation() {
    super::install_surfaces();
    // Default (true): a mis-indented standalone comment is re-indented to
    // the code column.
    let src = "proc f {} {\n        # over-indented\n    set x 1\n}\n";
    let aligned = fmt(src);
    assert!(
        aligned.contains("\n    # over-indented\n"),
        "default should re-indent comment to code column: {aligned:?}"
    );
    // Disabled: the comment keeps its original column.
    let config = FormatterConfig {
        align_comments_to_code: false,
        ..FormatterConfig::default()
    };
    let preserved = fmt_with(src, &config);
    assert!(
        preserved.contains("\n        # over-indented\n"),
        "disabled should preserve the original comment column: {preserved:?}"
    );
}

#[test]
fn enforce_braced_expr_off_by_default() {
    super::install_surfaces();
    // FP-guard: with the default config (off) bare exprs are untouched.
    assert_eq!(fmt("expr $a + $b\n"), "expr $a + $b\n");
}

#[test]
fn enforce_braced_expr_preserves_expansion_tail() {
    super::install_surfaces();
    // `expr {*}$pieces` expands the list before evaluating;
    // bracing it (`expr {{*}$pieces}`) would demote `{*}` to literal text
    // and break the expression. The rewrite must leave it alone.
    let config = FormatterConfig {
        enforce_braced_expr: true,
        ..FormatterConfig::default()
    };
    assert_eq!(
        fmt_with("expr {*}$pieces\n", &config),
        "expr {*}$pieces\n",
        "an expansion tail must not be braced"
    );
}

#[test]
fn replace_semicolons_disabled_keeps_commands_inline() {
    super::install_surfaces();
    // Default splits `a; b` onto two lines; disabling the
    // setting keeps them on one line joined by `; `.
    let split = fmt("puts a; puts b\n");
    assert!(
        split.contains("puts a\nputs b"),
        "default should split on `;`: {split:?}"
    );
    let config = FormatterConfig {
        replace_semicolons_with_newlines: false,
        ..FormatterConfig::default()
    };
    let joined = fmt_with("puts a; puts b\n", &config);
    assert!(
        joined.contains("puts a; puts b"),
        "disabled should keep `;`-joined commands inline: {joined:?}"
    );
}

#[test]
fn bare_dollar_in_quoted_string_is_not_brace_wrapped() {
    super::install_surfaces();
    // A lone `$` inside a double-quoted string is literal
    // data; formatting must not turn `"cost: $"` into `"cost: {$}"`.
    let out = fmt("puts \"cost: $\"\n");
    assert!(out.contains("\"cost: $\""), "{out:?}");
    assert!(!out.contains("{$}"), "bare $ was brace-wrapped: {out:?}");
}

#[test]
fn backslash_newline_keeps_preceding_spaces_in_quoted_string() {
    super::install_surfaces();
    // Tcl replaces `\<nl><following-ws>` with a single
    // space but keeps whitespace *before* the backslash. `"a \<nl> b"` is
    // the value `a  b` (two spaces) — the pre-backslash space must survive.
    let out = fmt("puts \"a \\\n b\"\n");
    assert!(
        out.contains("\"a  b\""),
        "expected two spaces preserved: {out:?}"
    );
}

#[test]
fn backslash_newline_collapse_handles_crlf() {
    super::install_surfaces();
    // A `\<CR><LF>` continuation collapses exactly like `\<LF>` (the old
    // LF-only normalisation left the `\` and CRLF in place). In a quoted
    // string the pre-backslash space is data and survives (`a  b`)…
    let out = fmt("puts \"a \\\r\n b\"\n");
    assert!(
        out.contains("\"a  b\""),
        "expected CRLF continuation collapsed with data space kept: {out:?}"
    );
    // …while in a command substitution the whole run is one separator.
    let out = fmt("set y [string cat a \\\r\n  b]\n");
    assert!(
        out.contains("[string cat a b]"),
        "expected CRLF continuation collapsed to one separator: {out:?}"
    );
}

#[test]
fn trim_preserves_multiline_braced_string_interior() {
    super::install_surfaces();
    // Trailing spaces *inside* a multi-line braced word are
    // string data and must survive the trailing-whitespace pass.
    let input = "set x {line1   \nline2}\n";
    let out = fmt(input);
    assert!(
        out.contains("line1   \n"),
        "trailing spaces inside the braced string were stripped:\n{out:?}"
    );
}

#[test]
fn trailing_trim_preserves_spaces_inside_multiline_braces() {
    super::install_surfaces();
    // The spaces before the newline live inside the braced word, so they
    // are part of the Tcl string value — trimming them would change the
    // runtime string, not just presentation (default trim is enabled).
    let out = fmt("set x {foo   \n   bar}\n");
    assert!(
        out.contains("foo   \n"),
        "significant whitespace inside braces preserved: {out:?}",
    );
}

#[test]
fn trim_preserves_multiline_quoted_string_interior() {
    super::install_surfaces();
    let input = "set x \"line1   \nline2\"\n";
    let out = fmt(input);
    assert!(
        out.contains("line1   \n"),
        "trailing spaces inside the quoted string were stripped:\n{out:?}"
    );
}

#[test]
fn trailing_trim_still_trims_ordinary_code_lines() {
    super::install_surfaces();
    // A trailing run of spaces on a real code line (not inside a literal)
    // is still trimmed.
    let out = fmt("set a 1   \nset b 2\n");
    assert_eq!(out, "set a 1\nset b 2\n");
}

#[test]
fn irule_brace_chain_gets_a_space() {
    super::install_surfaces();
    // TMM accepts `}{` (e.g. `if {expr}{body}`); with the f5-irules lexer
    // preset the formatter parses it as two words and re-emits `} {`.
    let registry = CommandRegistry::build_default();
    let config = FormatterConfig::for_profile(tcl_dialect::DialectProfile::irules());
    let out = format_tcl(
        "if { 1 }{\n    pool p\n}\n",
        &config,
        registry.facts(),
        analyse_for_formatting,
    );
    assert!(!out.contains("}{"), "left `}}{{` unfixed:\n{out}");
    assert!(out.contains("} {"), "no `}} {{`:\n{out}");

    // Plain-Tcl default preset does not synthesise the separator, so it
    // leaves the (invalid-in-stock-Tcl) input alone rather than inventing a
    // parse — no accidental change to non-iRule formatting.
    let plain = format_tcl(
        "if { 1 }{\n    pool p\n}\n",
        &FormatterConfig::default(),
        registry.facts(),
        analyse_for_formatting,
    );
    assert!(
        plain.contains("}{"),
        "default preset should not rewrite `}}{{`"
    );
}

#[test]
fn the_irules_profile_alone_decides_the_ghost_separator() {
    super::install_surfaces();
    // The dialect reaches the formatter as one resolved
    // profile, so a caller that names iRules — under either spelling —
    // gets the iRules lexer, and one that names a Tcl release does not.
    // `}{` is the discriminator: TMM parses it as two words, stock Tcl
    // does not.
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let source = "when HTTP_REQUEST {\n    if { 1 }{\n        pool p\n    }\n}\n";
    for spelling in ["f5-irules", "irules", "tcl-irule"] {
        let out = format_tcl(
            source,
            &FormatterConfig::for_profile(profile_of(spelling)),
            registry.facts(),
            analyse_for_formatting,
        );
        assert!(out.contains("} {"), "{spelling} emitted no `}} {{`:\n{out}");
        assert!(
            !out.contains("}{"),
            "{spelling} left `}}{{` unfixed:\n{out}"
        );
    }
    // The mismatched modern-Tcl profile — what a caller that forgets the
    // dialect gets — leaves the same bytes alone.
    let tcl9 = format_tcl(
        source,
        &FormatterConfig::for_profile(profile_of("tcl9.0")),
        registry.facts(),
        analyse_for_formatting,
    );
    assert!(
        tcl9.contains("}{"),
        "the Tcl 9 profile must not synthesise the separator:\n{tcl9}"
    );
}

#[test]
fn simple_command() {
    super::install_surfaces();
    check("puts hi\n", "puts hi\n");
}

#[test]
fn proc_body_indents() {
    super::install_surfaces();
    check("proc f {} {\nset x 1\n}\n", "proc f {} {\n    set x 1\n}\n");
}

#[test]
fn if_else() {
    super::install_surfaces();
    check(
        "if {$x} {\nputs a\n} else {\nputs b\n}\n",
        "if {$x} {\n    puts a\n} else {\n    puts b\n}\n",
    );
}

#[test]
fn nested_indentation() {
    super::install_surfaces();
    check(
        "proc f {} {\nif {1} {\nset x 1\n}\n}\n",
        "proc f {} {\n    if {1} {\n        set x 1\n    }\n}\n",
    );
}

#[test]
fn comments_preserved() {
    super::install_surfaces();
    check("#hello\n# spaced\nputs hi\n", "#hello\n# spaced\nputs hi\n");
}

#[test]
fn collapses_blank_lines_to_max() {
    super::install_surfaces();
    check("set x 1\n\n\n\nset y 2\n", "set x 1\n\n\nset y 2\n");
}

#[test]
fn switch_body() {
    super::install_surfaces();
    check(
        "switch $x {\na {\nputs 1\n}\nb {\nputs 2\n}\n}\n",
        "switch $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}\n",
    );
}

#[test]
fn switch_body_preserves_comments() {
    super::install_surfaces();
    // A comment line inside a case-list body must survive
    // formatting rather than being silently deleted.
    let out = fmt("switch $x {\n# note\na { puts 1 }\n}\n");
    assert!(
        out.contains("# note"),
        "switch-body comment was deleted:\n{out}"
    );
    assert!(out.contains("puts 1"), "arm body lost:\n{out}");
}

#[test]
fn switch_case_list_formatter_follows_release_matrix() {
    super::install_surfaces();
    let valid = "switch subject {\ndefault {\nputs hit\n}\n}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
        let out = fmt_dialect(valid, profile_of(dialect));
        assert!(
            out.contains("    default {\n        puts hit\n    }"),
            "{dialect} must format a normal case-list body:\n{out}"
        );
    }
    for subject in ["-regexp", "--"] {
        let ambiguous = format!("switch {subject} {{\ndefault {{\nputs hit\n}}\n}}\n");
        let old = fmt_dialect(&ambiguous, profile_of("tcl8.4"));
        assert!(
            !old.contains("        puts hit"),
            "Tcl 8.4 must not descend the invalid option-like two-word form {subject:?}:\n{old}"
        );
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0"] {
            let out = fmt_dialect(&ambiguous, profile_of(dialect));
            assert!(
                out.contains("    default {\n        puts hit\n    }"),
                "{dialect} must format the optionless two-word case list with subject {subject:?}:\n{out}"
            );
        }
    }
}

#[test]
fn incomplete_case_list_recovery_is_presentation_only_and_idempotent() {
    fn assert_fixed_point(
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        nested: &str,
    ) -> String {
        let once = fmt_dialect(source, dialect);
        assert!(
            once.contains(nested),
            "{} did not present the incomplete case list:\n{once}",
            dialect.name
        );
        assert_eq!(
            fmt_dialect(&once, dialect),
            once,
            "{} formatter recovery is not idempotent",
            dialect.name
        );
        once
    }
    super::install_surfaces();

    let ordinary = "switch subject {\na {\nputs hit\n}\norphan\n}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
        assert_fixed_point(
            ordinary,
            profile_of(dialect),
            "a {\n        puts hit\n    }",
        );
    }

    // An empty list is not a semantic case invocation, but remains a
    // formatter-local recoverable body position. Rendering it must stay
    // safe and must not change Tcl's erroneous source into a made-up
    // clause.
    let empty = "switch subject {}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
        assert_eq!(fmt_dialect(empty, profile_of(dialect)), empty, "{dialect}");
    }

    let option_like = "switch -regexp {\na {\nputs hit\n}\norphan\n}\n";
    let old = fmt_dialect(option_like, profile_of("tcl8.4"));
    assert!(
        !old.contains("        puts hit"),
        "Tcl 8.4 must not recover the invalid two-word option form:\n{old}"
    );
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0"] {
        assert_fixed_point(
            option_like,
            profile_of(dialect),
            "a {\n        puts hit\n    }",
        );
    }

    let aliased =
        fmt("interp alias {} pick {} switch\npick subject {\na {\nputs hit\n}\norphan\n}\n");
    assert!(
        aliased.contains("a {\n        puts hit\n    }"),
        "resolved alias did not inherit formatter recovery:\n{aliased}"
    );
    assert_eq!(fmt(&aliased), aliased);
}

#[test]
fn expect_case_list_formatter_preserves_descriptor_fields_and_formats_only_actions() {
    super::install_surfaces();
    let source = "expect {\n-regexp {a; b} {puts canonical}\n-re {c; d} {puts abbreviated}\n-glob \"hello world\" {puts quoted}\n-exact \"escaped\\ pattern\" {puts escaped}\n-timeout 5 timeout {puts timed}\n-i $spawn_id eof {puts eof}\n-- {-literal} {puts literal}\nfull_buffer\n}\n";
    let once = fmt_dialect(source, profile_of("expect"));
    assert_eq!(fmt_dialect(&once, profile_of("expect")), once, "{once}");

    for literal in [
        "-regexp {a; b} {",
        "-re {c; d} {",
        "-glob \"hello world\" {",
        "-exact \"escaped\\ pattern\" {",
        "-timeout 5 timeout {",
        "-i $spawn_id eof {",
        "-- {-literal} {",
    ] {
        assert!(
            once.contains(literal),
            "descriptor field changed: {literal:?}\n{once}"
        );
    }
    for action in [
        "puts canonical",
        "puts abbreviated",
        "puts quoted",
        "puts escaped",
        "puts timed",
        "puts eof",
        "puts literal",
    ] {
        assert!(
            once.contains(&format!("        {action}")),
            "action was not formatted: {action:?}\n{once}"
        );
    }
    assert!(
        once.contains("    full_buffer\n"),
        "omitted final action was invented or lost:\n{once}"
    );
    assert!(
        !once.contains("        a\n"),
        "regex data was formatted as a script:\n{once}"
    );
    assert!(
        !once.contains("        c\n"),
        "abbreviated regex data was formatted as a script:\n{once}"
    );

    for source in [
        "expect {\n-bogus {a; b} {puts opaque}\n}\n",
        "expect {\n-timeout\n}\n",
    ] {
        let formatted = fmt_dialect(source, profile_of("expect"));
        assert_eq!(
            fmt_dialect(&formatted, profile_of("expect")),
            formatted,
            "{formatted}"
        );
        assert!(
            !formatted.contains("        a\n"),
            "malformed data was treated as an action:\n{formatted}"
        );
    }

    // Once a descriptor flag cannot be resolved, no later apparent
    // pattern/action pairing is proven. The formatter must keep the
    // entire case-list value opaque rather than resynchronising at `q`
    // or `x` and interpreting data as Tcl scripts.
    for malformed in [
        "expect {\n-bogus p q {puts falsely_formatted}\nx {puts also_formatted}\n}\n",
        "expect {\n-n p {puts ambiguous}\nx {puts also_ambiguous}\n}\n",
        "expect {\n-timeout\n}\n",
    ] {
        let formatted = fmt_dialect(malformed, profile_of("expect"));
        assert_eq!(formatted, malformed, "malformed list was rewritten");
        assert_eq!(fmt_dialect(&formatted, profile_of("expect")), formatted);
    }
    let dynamic = fmt_dialect(
        "expect {\n-re $pattern {puts dynamic}\n}\n",
        profile_of("expect"),
    );
    assert!(
        dynamic.contains("-re $pattern {"),
        "dynamic pattern changed:\n{dynamic}"
    );
    assert!(
        dynamic.contains("        puts dynamic"),
        "proven action was not formatted:\n{dynamic}"
    );
}

#[test]
fn control_flow_always_expands() {
    super::install_surfaces();
    check("if {$x} { return }\n", "if {$x} {\n    return\n}\n");
}

#[test]
fn while_body() {
    super::install_surfaces();
    check("while {$x} {\nincr x\n}\n", "while {$x} {\n    incr x\n}\n");
}

#[test]
fn foreach_body() {
    super::install_surfaces();
    check(
        "foreach i {1 2 3} {\nputs $i\n}\n",
        "foreach i {1 2 3} {\n    puts $i\n}\n",
    );
}

#[test]
fn qualified_control_flow_formats_like_the_bare_form() {
    super::install_surfaces();
    for (bare, qualified) in [
        ("if {$x} then {\nputs yes\n} else {\nputs no\n}\n", "::if"),
        ("for {set i 0} {$i < 3} {incr i} {\nputs $i\n}\n", "::for"),
        (
            "try {\nrisky\n} on error {msg opts} {\nputs $msg\n}\n",
            "::try",
        ),
        ("while {$x} {\nincr x\n}\n", "::while"),
    ] {
        let head = bare.split_whitespace().next().expect("a head word");
        let qualified_src = bare.replacen(head, qualified, 1);
        let want = fmt(bare).replacen(head, qualified, 1);
        assert_eq!(
            fmt(&qualified_src),
            want,
            "{qualified} formatted differently from {head}"
        );
    }
}

#[test]
fn for_keeps_start_and_next_inline() {
    super::install_surfaces();
    check(
        "for {set i 0} {$i < 3} {incr i} {\nputs $i\n}\n",
        "for {set i 0} {$i < 3} {incr i} {\n    puts $i\n}\n",
    );
}

#[test]
fn every_if_clause_shape_formats() {
    super::install_surfaces();
    check(
        "if {$a} {\nx\n} elseif {$b} then {\ny\n} elseif {$c} {\nz\n} else {\nw\n}\n",
        "if {$a} {\n    x\n} elseif {$b} then {\n    y\n} elseif {$c} {\n    z\n} else {\n    w\n}\n",
    );
    // Implicit else — the trailing bare body is still a body.
    check(
        "if {$a} {\nx\n} {\ny\n}\n",
        "if {$a} {\n    x\n} {\n    y\n}\n",
    );
}

#[test]
fn every_try_handler_shape_formats() {
    super::install_surfaces();
    let out =
        fmt("try {\na\n} on error {m o} {\nb\n} trap {POSIX} {m o} {\nc\n} finally {\nd\n}\n");
    assert!(out.contains("} on error {m o} {"), "{out}");
    assert!(out.contains("} trap {POSIX} {m o} {"), "{out}");
    assert!(out.contains("} finally {"), "{out}");
}

#[test]
fn keyword_lookalike_data_words_are_not_keywords() {
    super::install_surfaces();
    check("puts else\n", "puts else\n");
    check("lappend l on trap finally\n", "lappend l on trap finally\n");
    // A user proc named `if` in a *namespace* is a different command
    // entirely — `ns::if` does not resolve to the built-in (only the
    // absolute global `::if` does), so its braced argument is left as a
    // plain word rather than reformatted as a control-flow body.
    check("ns::if {$a} {\nx\n}\n", "ns::if {$a} {\nx\n}\n");
}

#[test]
fn then_in_the_else_body_slot_is_not_a_keyword() {
    super::install_surfaces();
    // And formatting stays a fixed point over the shape.
    let once = fmt("if {1} {a} else then\n");
    assert_eq!(fmt(&once), once, "{once}");
}

#[test]
fn dynamic_head_is_left_alone() {
    super::install_surfaces();
    check(
        "{*}$cmd {$x} {\nputs hi\n}\n",
        "{*}$cmd {$x} {\nputs hi\n}\n",
    );
}

#[test]
fn malformed_clauses_stay_stable_and_idempotent() {
    super::install_surfaces();
    for src in [
        "if {$a}\n",
        "if {$a} {\nx\n} elseif\n",
        "try\n",
        "for {set i 0} {$i < 3}\n",
    ] {
        let once = fmt(src);
        let twice = fmt(&once);
        assert_eq!(once, twice, "not idempotent for {src:?}:\n{once}\n{twice}");
    }
}

#[test]
fn original_source_formatting_keeps_opaque_formal_word_verbatim() {
    super::install_surfaces();
    // Implementation contract: naming.editor.original-native-formal-list-formatting
    // docs/design/analysis/name-resolution-proofs/original-native-formal-list-formatting.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let output = fmt_dialect(r"proc p {a\uD800    b} {return}", profile_of(name));
        assert!(output.contains(r"{a\uD800    b}"), "{name}: {output}");
        let output = fmt_dialect("proc p {a    b} {return}", profile_of(name));
        assert!(output.starts_with("proc p {a b} "), "{name}: {output}");
    }
}

#[test]
fn param_list_normalised() {
    super::install_surfaces();
    check(
        "proc f {a    b   c} {\nreturn\n}\n",
        "proc f {a b c} {\n    return\n}\n",
    );
}

#[test]
fn param_list_malformed_preserved_verbatim() {
    super::install_surfaces();
    // `a "b` is a brace-balanced word, so the formatter sees it as the
    // parameter list — but it is not a well-formed *list* (unmatched
    // quote), so there is nothing safe to re-render.
    let out = fmt("proc f {a \"b} {return}\n");
    assert!(
        out.contains("{a \"b}"),
        "malformed parameter list was rewritten:\n{out}"
    );
}

#[test]
fn param_list_shapes_round_trip_and_are_idempotent() {
    super::install_surfaces();
    for src in [
        "proc f {a {b 1} c} {return}\n",
        "proc f {args} {return}\n",
        "proc f {{a {}} args} {return}\n",
        "proc f {{opts {-x 1 -y 2}}} {return}\n",
        "proc f {naïve {héllo wörld}} {return}\n",
        "proc f {a\\\r\n b} {return}\n",
    ] {
        let once = fmt(src);
        let twice = fmt(&once);
        assert_eq!(once, twice, "not idempotent for {src:?}:\n{once}\n{twice}");
    }
    // Defaults keep their element boundaries.
    assert!(fmt("proc f {a   {b 1}   c} {return}\n").starts_with("proc f {a {b 1} c} {"));
    // A nested-brace default is one element, braces intact.
    assert!(fmt("proc f {{opts {-x 1}}} {return}\n").starts_with("proc f {{opts {-x 1}}} {"));
    // CRLF continuations behave exactly like LF ones.
    assert!(fmt("proc f {a\\\r\n b} {return}\n").starts_with("proc f {a b} {"));
}

#[test]
fn quoted_string_preserved() {
    super::install_surfaces();
    check("puts \"hello $name\"\n", "puts \"hello $name\"\n");
}

#[test]
fn apply_lambda_body_indents_and_params_normalise() {
    super::install_surfaces();
    check(
        "apply {dir {\nputs    $dir\nset x 1\n}} /tmp\n",
        "apply {{dir} {\n    puts $dir\n    set x 1\n}} /tmp\n",
    );
}

#[test]
fn apply_lambda_namespace_element_preserved() {
    super::install_surfaces();
    check(
        "apply {dir {\nputs    $dir\n} ::foo} /tmp\n",
        "apply {{dir} { puts $dir } ::foo} /tmp\n",
    );
}

#[test]
fn apply_lambda_body_with_backslash_escape_decodes() {
    super::install_surfaces();
    check(r"apply {{} puts\ hi}", "apply {{} { puts hi }}\n");
}

#[test]
fn force_split_long_line() {
    super::install_surfaces();
    check(
        "mycommand argumentone argumenttwo argumentthree argumentfour argumentfive argumentsix argumentseven argumenteight argumentnine\n",
        "mycommand argumentone argumenttwo argumentthree argumentfour argumentfive argumentsix argumentseven argumenteight \\\n    argumentnine\n",
    );
}

#[test]
fn bracket_continuations_preserve_nested_word_data() {
    super::install_surfaces();
    // naming.editor.original-source-whitespace-geometry
    // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
    let source = "set x [list \\\n \"a \\\n b\" {c \\\n d}]\n";
    let result = fmt(source);
    assert!(
        result.contains("[list \"a \\\n b\" {c \\\n d}]"),
        "{result:?}"
    );
}

#[test]
fn multiline_braced_data_keeps_its_original_continuation() {
    super::install_surfaces();
    // naming.editor.original-source-whitespace-geometry
    // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
    let source = "set x {a \\\n b}\n";
    for name in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        let profile = profile_of(name);
        let context = tcl_registry::model::ingress::context_for_profile(profile);
        assert_eq!(
            format_tcl(
                source,
                &FormatterConfig::for_profile(profile),
                context.commands().facts(),
                analyse_for_formatting,
            ),
            source,
            "{name}"
        );
    }
}

/// A backslash-newline inside braces is word data, so its indentation stays
/// while the enclosing body is re-indented: tclsh 8.4–9.1 print
/// `{alpha  beta}` before and after (#2626).
#[test]
fn braced_continuation_keeps_its_indentation_while_the_body_is_reindented_2626() {
    super::install_surfaces();
    for name in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        let profile = profile_of(name);
        let context = tcl_registry::model::ingress::context_for_profile(profile);
        let format = |source: &str| {
            format_tcl(
                source,
                &FormatterConfig::for_profile(profile),
                context.commands().facts(),
                analyse_for_formatting,
            )
        };
        let flat = "set value {alpha \\\n    beta}\nputs [list $value]\n";
        assert_eq!(format(flat), flat, "{name}");
        assert_eq!(
            format("proc p {} {\nset value {alpha \\\nbeta}\n        puts [list $value]\n}\n"),
            "proc p {} {\n    set value {alpha \\\nbeta}\n    puts [list $value]\n}\n",
            "{name}"
        );
    }
}

#[test]
fn a_nameless_dollar_keeps_its_spelling() {
    super::install_surfaces();
    // A `$` that opens no name is text: re-spelling it `{$}` makes
    // `puts {$}-` an "extra characters after close-brace" error and turns
    // `a$-` into `a{$}-`. tclsh 8.4–9.1 print the same before and after.
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        let profile = profile_of(dialect);
        for source in [
            "puts $-\n",
            "puts $$x\n",
            "puts a$-\n",
            "puts $é\n",
            "puts {$}\n",
        ] {
            assert_eq!(fmt_dialect(source, profile), source, "{dialect}");
        }
        let out = fmt_dialect(
            "proc p {} {\n    set 変数 local\n    puts $変数\n}\n",
            profile,
        );
        assert!(out.contains("    puts $変数\n"), "{dialect}: {out}");
    }
}

#[test]
fn force_expr_wrap() {
    super::install_surfaces();
    check(
        "if {$variableaaaa == 1 && $variablebbbb == 2 && $variablecccc == 3 && $variabledddd == 4 && $variableeeee == 5 && $variableffff == 6} {\nputs hi\n}\n",
        "if {\n    $variableaaaa == 1\n    && $variablebbbb == 2\n    && $variablecccc == 3\n    && $variabledddd == 4\n    && $variableeeee == 5\n    && $variableffff == 6\n} {\n    puts hi\n}\n",
    );
}

#[test]
fn semicolon_splits_commands() {
    super::install_surfaces();
    check("set x 1; set y 2\n", "set x 1\nset y 2\n");
}

#[test]
fn empty_proc_body() {
    super::install_surfaces();
    check("proc f {} {}\n", "proc f {} {}\n");
}

#[test]
fn try_finally() {
    super::install_surfaces();
    check(
        "try {\nfoo\n} finally {\nbar\n}\n",
        "try {\n    foo\n} finally {\n    bar\n}\n",
    );
}

#[test]
fn command_substitution_preserved() {
    super::install_surfaces();
    check("set y [expr {1+2}]\n", "set y [expr {1+2}]\n");
}

#[test]
fn expand_prefix_preserved() {
    super::install_surfaces();
    check("puts {*}$args\n", "puts {*}$args\n");
}

#[test]
fn multi_hash_comment() {
    super::install_surfaces();
    check("## section\nputs hi\n", "## section\nputs hi\n");
}

#[test]
fn trailing_comment() {
    super::install_surfaces();
    check("puts hi\n# trailing\n", "puts hi\n# trailing\n");
}

#[test]
fn deeply_nested_bodies() {
    super::install_surfaces();
    check(
        "proc f {} {\nforeach x $list {\nif {$x} {\nputs $x\n}\n}\n}\n",
        "proc f {} {\n    foreach x $list {\n        if {$x} {\n            puts $x\n        }\n    }\n}\n",
    );
}

#[test]
fn enforce_braced_variables_rewrites_dollar_refs() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cfg = FormatterConfig {
        enforce_braced_variables: true,
        ..FormatterConfig::default()
    };
    assert_eq!(
        format_tcl("puts $x\n", &cfg, registry.facts(), analyse_for_formatting),
        "puts ${x}\n"
    );
}

/// Each word means something else in the other form.
#[test]
fn issue_3603_enforced_braces_keep_what_a_word_means() {
    super::install_surfaces();
    let config = FormatterConfig {
        enforce_braced_variables: true,
        enforce_braced_expr: true,
        ..FormatterConfig::default()
    };
    for source in [
        "puts $b($k)\n",
        "expr \"$a + 1\"\n",
        "expr {$a} + 1\n",
        "expr $a\\ +1\n",
        "if $a\\ >1 {\n    puts 1\n}\n",
    ] {
        let formatted = fmt_with(source, &config);
        let words = |text: &str| text.replace("${a}", "$a");
        assert_eq!(words(&formatted), source);
    }
    assert_eq!(fmt_with("expr $a + 1\n", &config), "expr {${a} + 1}\n");
}

#[test]
fn blank_lines_between_procs() {
    super::install_surfaces();
    check(
        "proc a {} {\nreturn\n}\nproc b {} {\nreturn\n}\n",
        "proc a {} {\n    return\n}\n\nproc b {} {\n    return\n}\n",
    );
}

#[test]
fn formatting_follows_an_aliased_body_command() {
    super::install_surfaces();
    assert!(body_was_expanded(
        "interp alias {} maybe {} if\nmaybe {$x} {puts a}\n"
    ));
    // The `::`-qualified spelling of the alias classifies alike.
    assert!(body_was_expanded(
        "interp alias {} maybe {} if\n::maybe {$x} {puts a}\n"
    ));
    // Guard: an unbound `maybe` has no body argument, so its braced word
    // is left exactly as written.
    assert!(!body_was_expanded("set y 1\nmaybe {$x} {puts a}\n"));
}

#[test]
fn formatting_follows_a_renamed_body_command() {
    super::install_surfaces();
    assert!(body_was_expanded("rename if maybe\nmaybe {$x} {puts a}\n"));
    // The old spelling is gone from the rename onwards.
    assert!(
        !body_was_expanded("rename if maybe\nif {$x} {puts a}\n"),
        "a renamed-away `if` must not keep the built-in's layout"
    );
}

#[test]
fn formatting_abstains_for_a_builtin_shadowed_by_a_user_proc() {
    super::install_surfaces();
    assert!(
        !body_was_expanded("proc if {c b} { return 1 }\nif {$x} {puts a}\n"),
        "a user `proc if` takes the name over; no registry layout applies"
    );
    // Guard: the unshadowed built-in still expands.
    assert!(body_was_expanded("set y 1\nif {$x} {puts a}\n"));
}

#[test]
fn formatting_abstains_for_a_dynamic_binding() {
    super::install_surfaces();
    assert!(
        !body_was_expanded("rename $old maybe\nmaybe {$x} {puts a}\n"),
        "a dynamic rename must not give `maybe` a body layout"
    );
    assert!(
        body_was_expanded("rename $old maybe\nif {$x} {puts a}\n"),
        "a dynamic rename must not take `if`'s layout away either"
    );
}

#[test]
fn formatting_follows_an_aliased_clause_list_command() {
    super::install_surfaces();
    let formatted = fmt("interp alias {} pick {} switch\npick $v {a {puts 1} b {puts 2}}\n");
    assert!(
        formatted.contains("a {\n        puts 1\n    }"),
        "an alias of `switch` must get the clause-list layout; got:\n{formatted}"
    );
    // Guard: an unbound `pick` keeps its braced word verbatim.
    let formatted = fmt("set y 1\npick $v {a {puts 1} b {puts 2}}\n");
    assert!(!formatted.contains("a {\n        puts 1\n    }"));
}

#[test]
fn case_list_alias_formatting_uses_the_binding_at_each_call_position() {
    super::install_surfaces();
    let source = concat!(
        "catch {pick subject {default {puts before_alias}}}\n",
        "interp alias {} pick {} switch\n",
        "pick subject {default {puts through_alias}}\n",
        "interp alias {} pick {}\n",
        "catch {pick subject {default {puts deleted_alias}}}\n",
        "interp alias {} pick {} puts\n",
        "catch {pick subject {default {puts rebound_other}}}\n",
        "interp alias {} pick {} switch\n",
        "pick subject {default {puts rebound_switch}}\n",
    );
    let formatted = fmt(source);

    for opaque in ["before_alias", "deleted_alias", "rebound_other"] {
        assert!(
            formatted.contains(&format!("default {{puts {opaque}}}")),
            "binding state at {opaque} was applied retroactively:\n{formatted}"
        );
        assert!(!case_list_action_was_expanded(&formatted, opaque));
    }
    for active in ["through_alias", "rebound_switch"] {
        assert!(
            case_list_action_was_expanded(&formatted, active),
            "live switch alias did not format {active}:\n{formatted}"
        );
    }
    assert_eq!(fmt(&formatted), formatted);
}

#[test]
fn case_list_rename_formatting_uses_the_binding_at_each_call_position() {
    super::install_surfaces();
    let source = concat!(
        "catch {pick subject {default {puts before_rename}}}\n",
        "rename switch pick\n",
        "pick subject {default {puts after_rename}}\n",
        "rename pick {}\n",
        "catch {pick subject {default {puts after_delete}}}\n",
    );
    let formatted = fmt(source);
    for opaque in ["before_rename", "after_delete"] {
        assert!(formatted.contains(&format!("default {{puts {opaque}}}")));
        assert!(!case_list_action_was_expanded(&formatted, opaque));
    }
    assert!(case_list_action_was_expanded(&formatted, "after_rename"));
    assert_eq!(fmt(&formatted), formatted);
}

#[test]
fn rooted_and_namespaced_case_list_aliases_format_at_their_positions() {
    super::install_surfaces();
    let source = concat!(
        "catch {::root_pick subject {default {puts before_root}}}\n",
        "catch {::case_alias::pick subject {default {puts before_namespace}}}\n",
        "namespace eval ::case_alias {}\n",
        "interp alias {} ::root_pick {} ::switch\n",
        "interp alias {} ::case_alias::pick {} switch\n",
        "::root_pick subject {default {puts rooted_alias}}\n",
        "::case_alias::pick subject {default {puts namespaced_alias}}\n",
    );
    let formatted = fmt(source);
    for opaque in ["before_root", "before_namespace"] {
        assert!(formatted.contains(&format!("default {{puts {opaque}}}")));
        assert!(!case_list_action_was_expanded(&formatted, opaque));
    }
    for active in ["rooted_alias", "namespaced_alias"] {
        assert!(
            case_list_action_was_expanded(&formatted, active),
            "qualified switch alias did not format {active}:\n{formatted}"
        );
    }
    assert_eq!(fmt(&formatted), formatted);
}

#[test]
fn a_declaration_documents_member_blocks_indent_at_every_depth() {
    super::install_surfaces();
    let source = "speclib demo 1 {\ncommand foo {\nsynopsis {foo value}\narity 1\n}\n}";
    let config = FormatterConfig::for_dialect("spectcl");
    assert_eq!(
        format_tcl(
            source,
            &config,
            tcl_registry::model::static_context_for("spectcl")
                .commands()
                .facts(),
            analyse_for_formatting,
        ),
        "speclib demo 1 {\n    command foo {\n        synopsis {foo value}\n        arity 1\n    }\n}\n"
    );
}

mod provider_tests {
    use super::analyse_for_formatting;
    use tcl_ide_edit::rename::TextEdit;
    use tcl_ide_format::formatting::*;
    use tcl_ide_model::positions::LspRange;
    use tcl_registry::CommandRegistry;

    #[test]
    fn analysed_formatting_keeps_current_source_and_typed_unavailability() {
        // naming.editor.original-source-formatting
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
        use tcl_model::input::ResolvedAnalysisInput;
        super::super::install_surfaces();
        let source = "if 1 {\nset value 1\n}\n";
        let config = FormatterConfig::default();
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
        let range = LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 2,
            end_character: 1,
        };
        let expected = formatting_with_analysis(source, &config, &analysis);
        assert_ne!(expected, [] as [tcl_ide_edit::rename::TextEdit; 0]);
        assert_ne!(
            range_formatting_with_analysis(source, range, &config, &analysis),
            [] as [tcl_ide_edit::rename::TextEdit; 0]
        );
        let mut unavailable = analysis.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl".into(),
            overlay: 1,
        });
        assert!(unavailable.resolved_input.is_some());
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        let mut changed = analysis.clone();
        changed.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        let mut foreign = analysis.clone();
        let input = foreign.resolved_input.take().unwrap();
        foreign.resolved_input = Some(ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::resolve_environment("tcl8.4").default_context_registry(),
            input.lexer_config(),
        ));
        for withdrawn in [&unavailable, &missing, &changed, &foreign] {
            assert_eq!(
                formatting_with_analysis(source, &config, withdrawn),
                [] as [tcl_ide_edit::rename::TextEdit; 0]
            );
            assert_eq!(
                range_formatting_with_analysis(source, range, &config, withdrawn),
                [] as [tcl_ide_edit::rename::TextEdit; 0]
            );
        }
        assert_eq!(
            formatting_with_analysis("set replacement 1", &config, &analysis),
            [] as [tcl_ide_edit::rename::TextEdit; 0]
        );
        assert_eq!(
            range_formatting_with_analysis("set replacement 1", range, &config, &analysis),
            [] as [tcl_ide_edit::rename::TextEdit; 0]
        );
    }

    #[test]
    fn analysed_formatting_keeps_original_terminators_and_lone_cr_analysis_currency() {
        // naming.editor.original-source-formatting
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
        super::super::install_surfaces();
        for ending in ["\n", "\r\n", "\r"] {
            let source = format!("if 1 {{{ending}set value 1{ending}}}{ending}");
            let analysis_source = tcl_lexer::normalise_lone_cr(&source);
            let analysis = tcl_irules::analyser().analyse(&analysis_source, "tcl");
            let edits = formatting_with_analysis(&source, &FormatterConfig::default(), &analysis);
            assert_eq!(edits.len(), 1);
            assert!(edits[0].new_text.ends_with(ending));
            assert_eq!(edits[0].range.end_line, 3);
            assert_eq!(edits[0].range.end_character, 0);
        }
    }

    #[test]
    fn analysed_formatting_joins_complete_original_alias_words_across_crlf_and_unicode() {
        // naming.editor.original-source-formatting
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
        // Source layout/edit coordinates only; captured prefixes gain no written word.
        super::super::install_surfaces();
        let source =
            "interp alias {} choose {} if 1\r\nchoose {if 1 {puts α}}\r\nset data {a\r\nb}\r\n";
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
        let config = FormatterConfig::default();
        let edits = formatting_with_analysis(source, &config, &analysis);
        assert_eq!(edits.len(), 1);
        assert!(
            edits[0].new_text.contains("choose {\r\n    if"),
            "{}",
            edits[0].new_text
        );
        assert!(
            edits[0].new_text.contains("        puts α\r\n"),
            "{}",
            edits[0].new_text
        );
        assert!(edits[0].new_text.contains("set data {a\r\nb}"));
        assert_eq!(edits[0].range.end_line, 4);
        assert_eq!(edits[0].range.end_character, 0);
        let selected = LspRange {
            start_line: 1,
            start_character: 0,
            end_line: 1,
            end_character: 30,
        };
        let range = range_formatting_with_analysis(source, selected, &config, &analysis);
        assert_eq!(range.len(), 1);
        assert!(range[0].new_text.contains("        puts α\r\n"));
        assert_eq!(range[0].range.start_line, 1);
        assert_eq!(range[0].range.end_line, 2);
        let data = LspRange {
            start_line: 3,
            start_character: 0,
            end_line: 3,
            end_character: 1,
        };
        assert_eq!(
            range_formatting_with_analysis(source, data, &config, &analysis),
            [] as [tcl_ide_edit::rename::TextEdit; 0]
        );
    }

    #[test]
    fn analysed_formatting_keeps_replaced_unknown_and_provider_barrier_purposes_separate() {
        // naming.editor.original-source-formatting
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
        // The coverage field neither closes unknown dispatch nor cancels authentic syntax advice.
        super::super::install_surfaces();
        let config = FormatterConfig::default();
        for source in [
            "proc if {args} {}; if 1 {puts α}\r\n",
            "mystery 1 {puts α}\r\n",
        ] {
            let analysis = tcl_irules::analyser().analyse(source, "tcl");
            let edits = formatting_with_analysis(source, &config, &analysis);
            let output = edits.first().map_or(source, |edit| edit.new_text.as_str());
            assert!(!output.contains("    puts α"), "{output}");
            assert!(output.contains("{puts α}"), "{output}");
        }
        let source = "if 1 {puts α}\r\n";
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
        let positive = formatting_with_analysis(source, &config, &analysis);
        assert_eq!(positive.len(), 1);
        assert!(positive[0].new_text.contains("    puts α\r\n"));
    }

    #[test]
    fn analysed_formatting_retains_selected_definition_parent_body_geometry() {
        // naming.editor.original-source-formatting
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
        // Member script applicability comes from the genuine retained parent vocabulary.
        super::super::install_surfaces();
        for ending in ["\n", "\r\n", "\r"] {
            let source = format!("oo::class create C {{method m {{}} {{puts α}}}}{ending}");
            let selected_source = tcl_lexer::normalise_lone_cr(&source);
            let analysis = tcl_irules::analyser().analyse(&selected_source, "tcl");
            let edits = formatting_with_analysis(&source, &FormatterConfig::default(), &analysis);
            assert_eq!(edits.len(), 1, "{ending:?}");
            let expected = format!("    method m {{}} {{{ending}        puts α{ending}    }}");
            assert!(
                edits[0].new_text.contains(&expected),
                "{}",
                edits[0].new_text
            );
        }
    }

    #[test]
    fn analysed_formatting_member_vocabulary_precedes_same_spelling_global_alias() {
        // naming.editor.original-source-formatting
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
        // Genuine parent syntax; a global alias grants no member role or trait.
        super::super::install_surfaces();
        let source =
            "interp alias {} method {} if 1\r\noo::class create C {method m {} {puts α}}\r\n";
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
        let edits = formatting_with_analysis(source, &FormatterConfig::default(), &analysis);
        assert_eq!(edits.len(), 1);
        assert!(
            edits[0]
                .new_text
                .contains("    method m {} {\r\n        puts α\r\n    }"),
            "{}",
            edits[0].new_text,
        );
    }

    fn range_fmt(source: &str, range: LspRange) -> Vec<TextEdit> {
        let registry = tcl_registry::CommandRegistry::build_default();
        range_formatting(
            source,
            range,
            &FormatterConfig::default(),
            registry.facts(),
            analyse_for_formatting,
        )
    }

    #[test]
    fn range_formatting_withdraws_before_analysis_above_lexical_budget() {
        super::super::install_surfaces();
        // Implementation contract: naming.editor.original-source-formatting-budget
        // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting-budget.md
        let source = format!(
            "set value {{{}}}\r\n",
            "{".repeat(128) + "unformatted  " + &"}".repeat(128)
        );
        let registry = CommandRegistry::build_default();
        let config = FormatterConfig::default();
        let edits = range_formatting(
            &source,
            LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 0,
            },
            &config,
            registry.facts(),
            |_, _| panic!("over-budget input reached the analysis host"),
        );
        assert_eq!(edits, [] as [tcl_ide_edit::rename::TextEdit; 0]);
    }

    #[test]
    fn range_formatting_honours_configurable_indent_width() {
        super::super::install_surfaces();
        // The engine (not the old hardcoded 4-space formatter) drives
        // range formatting now, so a non-default `indent_size` is
        // respected — proving range and full-document formatting share
        // the same `FormatterConfig`-aware engine path.
        let registry = tcl_registry::CommandRegistry::build_default();
        let config = FormatterConfig {
            indent_size: 2,
            ..FormatterConfig::default()
        };
        let src = "proc foo {} {\nset x 1\n}\n";
        let edits = range_formatting(
            src,
            LspRange {
                start_line: 1,
                start_character: 0,
                end_line: 1,
                end_character: 100,
            },
            &config,
            registry.facts(),
            analyse_for_formatting,
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert!(
            edits[0].new_text.starts_with("  set x 1"),
            "expected 2-space indent; got {:?}",
            edits[0].new_text,
        );
    }

    #[test]
    fn already_formatted_returns_no_edits() {
        super::super::install_surfaces();
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "proc foo {} {\n    set x 1\n}\n";
        assert!(
            formatting(src, registry.facts(), analyse_for_formatting).is_empty(),
            "{:?}",
            formatting(src, registry.facts(), analyse_for_formatting)
        );
    }

    #[test]
    fn range_depth_uses_selected_bodies_and_ignores_quoted_braces() {
        super::super::install_surfaces();
        // naming.editor.original-source-whitespace-geometry
        // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
        let source = "set literal \"{\n}\"\nproc p {} {\nif {1} {\nset x 1\n}\n}\n";
        let edits = range_fmt(
            source,
            LspRange {
                start_line: 4,
                start_character: 0,
                end_line: 4,
                end_character: 100,
            },
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(edits[0].new_text, "        set x 1\n");
    }

    #[test]
    fn partial_data_word_ranges_preserve_exact_crlf_and_opaque_spelling() {
        super::super::install_surfaces();
        // naming.editor.original-source-whitespace-geometry
        // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
        for source in [
            "set x \"literal   \r\n{ \\uD800   \r\n}\"\r\n",
            "set x \"[set y \"inner   \r\ntext\"] outer\"\r\n",
            "set x {literal   \r\n{ \\uD800   \r\n}}\r\n",
            "unknown {set x 1   \r\nset y 2}\r\n",
        ] {
            let edits = range_fmt(
                source,
                LspRange {
                    start_line: 1,
                    start_character: 0,
                    end_line: 1,
                    end_character: 100,
                },
            );
            assert!(edits.is_empty(), "{source:?}: {edits:?}");
        }
    }

    #[test]
    fn range_formatting_emits_edit_for_dirty_range() {
        super::super::install_surfaces();
        let src = "set x 1   \n";
        let edits = range_fmt(
            src,
            LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 5,
            },
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert!(edits[0].new_text.contains("set x 1"), "{edits:?}");
        // Trailing whitespace stripped.
        assert!(!edits[0].new_text.contains("   "), "{edits:?}");
    }

    #[test]
    fn range_formatting_uses_tcl_source_newline_translation_for_crlf() {
        super::super::install_surfaces();
        // The formatter parses the selected CRLF document through Tcl's
        // source-channel boundary, but its edit still covers exactly the
        // first client line and preserves the document's CRLF convention.
        let src = "set x 1   \r\nset y 2\r\n";
        let edits = range_fmt(
            src,
            LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 100,
            },
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(edits[0].new_text, "set x 1\r\n");
        assert_eq!(edits[0].range.end_line, 1);
        assert_eq!(edits[0].range.end_character, 0);
    }

    #[test]
    fn range_formatting_no_edits_when_slice_is_clean() {
        super::super::install_surfaces();
        // Whole document is already formatted — range over a
        // clean slice should emit no edits.
        let src = "proc foo {} {\n    set x 1\n}\n";
        let edits = range_fmt(
            src,
            LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 2,
                end_character: 0,
            },
        );
        assert!(edits.is_empty(), "{edits:?}");
    }

    #[test]
    fn range_formatting_preserves_brace_depth_from_prefix() {
        super::super::install_surfaces();
        // Inside a proc body, the lines should be indented
        // 4 spaces.  Format only line 1 (the body's `set x`
        // line) — the formatter must pick up `depth = 1`
        // from the prefix walk.
        let src = "proc foo {} {\nset x 1\n}\n";
        let edits = range_fmt(
            src,
            LspRange {
                start_line: 1,
                start_character: 0,
                end_line: 1,
                end_character: 100,
            },
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
        // Inside the proc body — should be indented 4 spaces.
        assert!(
            edits[0].new_text.starts_with("    set x 1"),
            "expected indented set; got {:?}",
            edits[0].new_text,
        );
    }

    #[test]
    fn range_formatting_resolves_aliases_at_the_slice_source_offset() {
        super::super::install_surfaces();
        let src = concat!(
            "interp alias {} pick {} switch\n",
            "pick subject {default {puts    through_alias}}\n",
        );
        let edits = range_fmt(
            src,
            LspRange {
                start_line: 1,
                start_character: 0,
                end_line: 1,
                end_character: 100,
            },
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert!(
            edits[0]
                .new_text
                .contains("default {\n        puts through_alias\n    }"),
            "the alias declaration before the selected slice was ignored: {edits:?}"
        );
    }

    #[test]
    fn range_formatting_clamps_end_at_eof() {
        super::super::install_surfaces();
        // Source has 2 lines; request a range whose end
        // extends past EOF.  Should still emit one valid
        // edit anchored at the final line's end.
        let src = "set x 1   \nset y 2\n";
        let edits = range_fmt(
            src,
            LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 99,
                end_character: 0,
            },
        );
        assert_eq!(edits.len(), 1, "{edits:?}");
    }
}

#[test]
fn selected_builtin_abbreviations_expand_only_when_unique_and_enabled() {
    super::install_surfaces();
    let mut config = FormatterConfig {
        expand_abbreviations: true,
        ..FormatterConfig::default()
    };
    assert_eq!(fmt_with("string le $s\n", &config), "string length $s\n");
    assert_eq!(
        fmt_with("string length $s\n", &config),
        "string length $s\n"
    );
    assert_eq!(fmt_with("string l $s\n", &config), "string l $s\n");
    assert_eq!(fmt_with("string zzz $s\n", &config), "string zzz $s\n");
    assert_eq!(
        fmt_with("lsearch -noc -al $x $p\n", &config),
        "lsearch -nocase -all $x $p\n"
    );
    assert_eq!(
        fmt_with("lsearch -a $x $p\n", &config),
        "lsearch -a $x $p\n"
    );
    assert_eq!(fmt_with("str length $s\n", &config), "str length $s\n");
    config.expand_abbreviations = false;
    assert_eq!(fmt_with("string le $s\n", &config), "string le $s\n");
    assert_eq!(
        fmt_with("lsearch -noc $x $p\n", &config),
        "lsearch -noc $x $p\n"
    );
}

#[test]
fn param_list_backslash_newline_preserves_arity() {
    super::install_surfaces();
    let out = fmt("proc f {a\\\n b} {return}\n");
    assert!(
        out.starts_with("proc f {a b} {"),
        "backslash-newline changed the parameter list:\n{out}"
    );
    assert!(
        !out.contains(r"a\ b"),
        "two parameters were fused into one defaulted parameter:\n{out}"
    );
    // The parsed signature agrees: two params, neither defaulted.
    let params = tcl_binding::signature_scan::params::parse_param_list(
        "a b",
        tcl_syntax::word_rules::WordValueRules::TCL,
    );
    assert_eq!(params.len(), 2);
    assert!(params.iter().all(|p| !p.has_default));
}

#[test]
fn param_list_escaped_space_stays_one_parameter() {
    super::install_surfaces();
    let out = fmt("proc f {a\\ b c} {return}\n");
    assert!(
        out.starts_with("proc f {{a b} c} {"),
        "escaped-space spec lost its element identity:\n{out}"
    );
    let params = tcl_binding::signature_scan::params::parse_param_list(
        "{a b} c",
        tcl_syntax::word_rules::WordValueRules::TCL,
    );
    assert_eq!(params.len(), 2);
    assert_eq!(params[0].name, "a");
    assert_eq!(params[0].default_value.as_deref(), Some("b"));
}

#[test]
fn variable_style_proposals_keep_original_array_indices_and_selected_name_grammar() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let config = FormatterConfig {
            enforce_braced_variables: true,
            ..FormatterConfig::for_dialect(dialect)
        };
        for (source, expected) in [
            ("puts $x\n", "puts ${x}\n"),
            ("puts \"v:$x\"\n", "puts \"v:${x}\"\n"),
            ("puts $a(k)\n", "puts $a(k)\n"),
            ("puts $a($i)\n", "puts $a($i)\n"),
            ("puts ${a($i)}\n", "puts ${a($i)}\n"),
            ("puts \"v:$a($i)\"\n", "puts \"v:$a($i)\"\n"),
            ("puts ${$n}\n", "puts ${$n}\n"),
            ("puts ${}\n", "puts ${}\n"),
            ("puts ${a{b}c}\n", "puts ${a{b}c}\n"),
        ] {
            assert_eq!(
                format_tcl(source, &config, registry.facts(), analyse_for_formatting),
                expected,
                "{dialect}"
            );
        }
    }
}

#[test]
fn analysed_member_layout_distinguishes_selected_global_and_unavailable_words() {
    super::install_surfaces();
    let source = "oo::class create C {\nmethod good {} {puts ordinary}\nif $condition {puts global}\nmethod missing {}\n}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl");
    let edits = tcl_ide_format::formatting::formatting_with_analysis(
        source,
        &FormatterConfig::default(),
        &analysis,
    );
    assert_eq!(edits.len(), 1);
    assert!(
        edits[0].new_text.contains("method good"),
        "{}",
        edits[0].new_text
    );
    assert!(
        edits[0].new_text.contains("method missing {}"),
        "{}",
        edits[0].new_text
    );
}

#[test]
fn formatter_selects_decoded_logical_roles_in_the_field_phase_only() {
    super::install_surfaces();
    let source = r"apply {{} if\ 1\ \{puts\ hi\}}";
    let formatted = fmt(source);
    assert!(formatted.contains("if 1 {puts hi}"), "{formatted}");
}

#[test]
fn original_formatter_body_parsing_keeps_bom_content_and_complete_parent_config() {
    super::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Original source presentation only; no callable or Native entry grant.
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let lexer_config = tcl_lexer::LexerConfig {
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
    };
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        lexer_config,
    );
    let config = FormatterConfig::for_profile(profile);
    for source in [
        "\u{feff}proc p {} {\u{feff}puts    1}",
        "apply {{} {\u{feff}puts    1}}",
        "switch x {x {\u{feff}puts    1}}",
    ] {
        let result = tcl_ide_format::formatting::format_tcl_with_input(
            source,
            &config,
            &input,
            analyse_for_formatting,
        );
        assert_eq!(
            result.matches('\u{feff}').count(),
            1,
            "{source:?}: {result:?}"
        );
    }
}

#[test]
fn procedure_spacing_uses_selected_source_traits() {
    super::install_surfaces();
    // naming.editor.original-source-formatting
    // docs/design/analysis/name-resolution-proofs/editor-original-source-formatting.md
    let profile = profile_of("tcl8.6");
    let registry = tcl_registry::model::ingress::context_for_profile(profile);
    let config = FormatterConfig {
        blank_lines_between_procs: 2,
        blank_lines_between_blocks: 1,
        ..FormatterConfig::for_profile(profile)
    };
    let qualified = format_tcl(
        "::proc first {} {}\n::proc second {} {}\n",
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert_eq!(qualified, "::proc first {} {}\n\n\n::proc second {} {}\n");
    let shadowed = format_tcl(
        "proc proc {args} {}\nproc first\nproc second\n",
        &config,
        registry.commands().facts(),
        analyse_for_formatting,
    );
    assert!(
        shadowed.ends_with("proc first\nproc second\n"),
        "{shadowed}"
    );
}
