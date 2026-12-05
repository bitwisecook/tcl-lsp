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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_dialect::model::{Family, SurfaceLayer};
use tcl_ide_assist::hover::{HoverKind, hover, hover_with_profile, qualified_symbol_hover};
use tcl_registry::CommandRegistry;

fn analyse(source: &str) -> AnalysisResult {
    let mut analyser = Analyser::new();
    analyser.analyse(source, "tcl8.6").clone()
}

fn analyse_for(source: &str, environment: &str) -> AnalysisResult {
    let mut analyser = Analyser::new();
    let input = analyser
        .prepare_analysis_input(environment)
        .expect("test environment has a complete analysis input");
    analyser = analyser.with_resolved_input(input);
    analyser.analyse(source, environment).clone()
}

#[test]
fn hover_on_dollar_var_returns_var_text() {
    super::install_surfaces();
    let source = "set x 1\nset y $x\n";
    let analysis = analyse(source);
    let result = hover(source, 1, 7, &analysis, None).expect("referenced variable hover");
    assert!(result.value.contains("Variable"), "{}", result.value);
    assert!(result.value.contains("`x`"), "{}", result.value);
}

#[test]
fn hover_on_proc_param_bareword_declaration_resolves() {
    super::install_surfaces();
    let source = "proc greet {name} { return $name }\n";
    let analysis = analyse(source);
    let result = hover(source, 0, 13, &analysis, None).expect("parameter hover");
    assert!(
        result.value.contains("**Variable** `name`"),
        "{}",
        result.value
    );
}

#[test]
fn hover_on_catch_resultvar_bareword_resolves() {
    super::install_surfaces();
    let source = "proc resolveSwitch {name def} {\n    catch {foo} name\n    return $name\n}\n";
    let analysis = analyse(source);
    let result = hover(source, 1, 17, &analysis, None).expect("catch result variable hover");
    assert!(
        result.value.contains("**Variable** `name`"),
        "{}",
        result.value
    );
}

#[test]
fn hover_on_var_surfaces_inferred_intrep() {
    super::install_surfaces();
    let source = "set x 1\nset y $x\n";
    let analysis = analyse(source);
    let registry = CommandRegistry::build_default();
    let result = hover(source, 1, 7, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        result.value.contains("**Variable** `x`"),
        "{}",
        result.value
    );
    assert!(
        result.value.contains("**Inferred intrep**: int"),
        "{}",
        result.value
    );
}

#[test]
fn hover_inference_keeps_same_named_variables_in_the_selected_source_body() {
    super::install_surfaces();
    for source in [
        "set same 1\nproc local {} {set same TEXT; puts $same}\n",
        "set same [gets stdin]\nproc local {} {set same TEXT; puts $same}\n",
        "proc first {} {set same 1; puts $same}\nproc second {} {set same TEXT; puts $same}\n",
    ] {
        let analysis = analyse(source);
        let cursor = u32::try_from(source.rfind("$same").unwrap() + 1).unwrap();
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(cursor, source);
        let registry = CommandRegistry::build_default();
        let result = hover(
            source,
            position.line,
            position.character.get(),
            &analysis,
            Some(registry.facts()),
        )
        .expect("selected local variable hover");
        assert!(
            result.value.contains("**Inferred intrep**: string"),
            "{}",
            result.value
        );
        assert!(
            !result.value.contains("**Inferred intrep**: int"),
            "{}",
            result.value
        );
        assert!(!result.value.contains("**Taint**"), "{}", result.value);
    }
}

#[test]
fn hover_inference_uses_the_represented_read_version_after_reassignment() {
    super::install_surfaces();
    let source = "proc local {} {set same 123; puts $same; set same TEXT; puts $same}\n";
    let analysis = analyse(source);
    let registry = CommandRegistry::build_default();
    let cursor = u32::try_from(source.rfind("$same").unwrap() + 1).unwrap();
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(cursor, source);
    let result = hover(
        source,
        position.line,
        position.character.get(),
        &analysis,
        Some(registry.facts()),
    )
    .expect("current variable read hover");
    assert!(
        result.value.contains("**Inferred intrep**: string"),
        "{}",
        result.value
    );
    assert!(
        !result.value.contains("**Inferred intrep**: int"),
        "{}",
        result.value
    );
}

#[test]
fn hover_on_pure_literal_surfaces_first_used_as() {
    super::install_surfaces();
    let source = "set l {1 2 3}\nllength $l\n";
    let analysis = analyse(source);
    let registry = CommandRegistry::build_default();
    let result = hover(source, 1, 9, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        result.value.contains("**Variable** `l`"),
        "{}",
        result.value
    );
    assert!(
        result
            .value
            .contains("**Inferred intrep**: string (first used as: list)"),
        "{}",
        result.value
    );
}

#[test]
fn hover_committed_producer_has_no_first_used_as() {
    super::install_surfaces();
    let source = "set l [list 1 2 3]\nllength $l\n";
    let analysis = analyse(source);
    let registry = CommandRegistry::build_default();
    let result = hover(source, 1, 9, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        !result.value.contains("first used as"),
        "committed producers must not carry the pushback label: {}",
        result.value
    );
}

#[test]
fn variable_hover_reports_reference_count_through_the_provider() {
    super::install_surfaces();
    let source = "set x 1\nset y $x\nset z $x\n";
    let analysis = analyse(source);
    let result = hover(source, 2, 7, &analysis, None).expect("variable hover");
    assert!(
        result.value.contains("**Variable** `x`"),
        "{}",
        result.value
    );
    assert!(result.value.contains("2 reference(s)"), "{}", result.value);
}

#[test]
fn special_var_hover_documents_auto_path() {
    super::install_surfaces();
    let source = "puts $auto_path\n";
    let analysis = analyse(source);
    let registry = CommandRegistry::build_default();
    let result = hover(source, 0, 8, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        result.value.contains("special variable"),
        "{}",
        result.value
    );
    assert!(result.value.contains("auto-loader"), "{}", result.value);
}

#[test]
fn special_var_hover_is_dialect_aware() {
    super::install_surfaces();
    let analysis = analyse_for("puts $auto_path\n", "f5-irules");
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    assert!(
        hover_with_profile(
            "puts $auto_path\n",
            0,
            8,
            &analysis,
            Some(registry.facts()),
            tcl_dialect::DialectProfile::irules(),
        )
        .is_none()
    );

    let source = "set x $tcl_platform(os)\n";
    let analysis = analyse_for(source, "f5-irules");
    let result = hover_with_profile(
        source,
        0,
        10,
        &analysis,
        Some(registry.facts()),
        tcl_dialect::DialectProfile::irules(),
    )
    .expect("iRules special-array hover");
    assert!(result.value.contains("special array"), "{}", result.value);
    assert!(result.value.contains("CMP"), "{}", result.value);
    assert!(
        result.value.contains("static::tcl_platform"),
        "{}",
        result.value
    );
}

fn position_of(source: &str, needle: &str) -> (u32, u32) {
    let offset = source.find(needle).expect("cursor text");
    let before = &source[..offset];
    let line = u32::try_from(before.bytes().filter(|byte| *byte == b'\n').count()).unwrap();
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let character = u32::try_from(before[line_start..].encode_utf16().count()).unwrap();
    (line, character)
}

#[test]
fn hover_global_call_fallback_is_deterministic() {
    super::install_surfaces();
    // No ::helper exists, so no candidate resolves; the lenient tail
    // fallback fires and must pick the lexicographically smallest
    // qualified name (::a::helper) on every repeat — never a
    // `HashMap`-iteration-order hijack.
    let src = "namespace eval z {\n    proc helper {a} { return 26 }\n}\nnamespace eval a {\n    proc helper {b} { return 1 }\n}\nhelper 1\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    let first = hover(src, 6, 2, &analysis, Some(registry.facts())).expect("hover on global call");
    assert!(first.value.contains("proc ::a::helper"), "{}", first.value);
    for attempt in 0..8 {
        let repeat =
            hover(src, 6, 2, &analysis, Some(registry.facts())).expect("hover on global call");
        assert_eq!(first, repeat, "attempt {attempt}: hover must be stable");
    }
}

#[test]
fn hover_on_proc_name_returns_signature() {
    super::install_surfaces();
    let src = "proc greet {name} { puts $name }\n";
    let analysis = analyse(src);
    let h = hover(src, 0, 6, &analysis, None).expect("expected hover for proc name");
    assert_eq!(h.kind, HoverKind::Markdown);
    assert!(h.value.contains("proc ::greet"), "{}", h.value);
    assert!(h.value.contains("name"), "{}", h.value);
}

#[test]
fn hover_namespace_proc_set_shadows_builtin_inside_namespace_only() {
    super::install_surfaces();
    // A namespace proc named like a builtin: inside ::ns the proc wins;
    // at global scope only the builtin resolves — a proc in an unrelated
    // namespace must not hijack builtin hover.
    let src = "namespace eval ns {\n    proc set {key value} { return $value }\n    set x 1\n}\nset y 2\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    let inside = hover(src, 2, 5, &analysis, Some(registry.facts())).expect("hover inside ns");
    assert!(inside.value.contains("proc ::ns::set"), "{}", inside.value);
    let global = hover(src, 4, 1, &analysis, Some(registry.facts())).expect("hover at global");
    assert!(global.value.contains("built-in"), "{}", global.value);
    assert!(!global.value.contains("::ns::set"), "{}", global.value);
}

#[test]
fn hover_on_proc_qualified_name() {
    super::install_surfaces();
    let src = "namespace eval ::ns { proc helper {} { return } }\n";
    let analysis = analyse(src);
    // Cursor on `helper` token at column ~28
    let h = hover(src, 0, 28, &analysis, None);
    // Either matches via simple name or qualified name; the
    // contract is that hover surfaces the proc when present.
    let h = h.expect("qualified proc declaration should have hover");
    assert!(h.value.contains("helper"), "{}", h.value);
}

#[test]
fn hover_on_ensemble_subcommand_resolves_target_proc() {
    super::install_surfaces();
    // TP — hover on an ensemble subcommand call
    // site surfaces the resolved target proc's own signature.
    let src = "namespace eval ::e {\n    namespace ensemble create -map {\n        foo ::e::Foo\n    }\n}\nproc ::e::Foo {args} { return \"foo: $args\" }\n\nputs [e foo bar]\n";
    let analysis = analyse(src);
    // Cursor on "foo" in `puts [e foo bar]` (0-based line 7, col 8).
    let h = hover(src, 7, 8, &analysis, None).expect("expected hover for ensemble subcommand");
    assert_eq!(h.kind, HoverKind::Markdown);
    assert!(h.value.contains("Ensemble subcommand"), "{}", h.value);
    assert!(h.value.contains("proc ::e::Foo"), "{}", h.value);
}

#[test]
fn hover_on_tk_ensemble_configure_splice_resolves_the_real_target() {
    super::install_surfaces();
    // TP — `tk`'s built-in ensemble is extended at
    // runtime via `namespace ensemble configure tk -map [dict merge
    // [namespace ensemble configure tk -map] {systray ::tk::systray}]`
    // (the real `tk/library/systray.tcl` idiom). Hover on the call
    // site's "systray" must surface the real `::tk::systray` proc, not
    // abstain or resolve a same-tail-name decoy elsewhere.
    // `::tk` and the `tk` ensemble exist only once Tk is loaded: without it
    // tclsh 8.6.18, 9.0.4 and 9.1.0 stop at `can't create procedure
    // "::tk::systray": unknown namespace`.
    let src = "package require Tk\nnamespace eval ::decoy {\n    proc systray {args} { return \"DECOY\" }\n}\nproc ::tk::systray {args} { return \"real systray: $args\" }\nnamespace ensemble configure tk -map [dict merge [namespace ensemble configure tk -map] {systray ::tk::systray}]\ntk systray create -image book\n";
    let analysis = analyse(src);
    // Cursor on "systray" in `tk systray create ...` (0-based line 6).
    let h = hover(src, 6, 5, &analysis, None).expect("expected hover for tk systray splice");
    assert_eq!(h.kind, HoverKind::Markdown);
    assert!(h.value.contains("proc ::tk::systray"), "{}", h.value);
    assert!(!h.value.contains("DECOY"), "{}", h.value);
}

#[test]
fn opt_proc_declaration_and_call_site_both_hover_the_real_args_only_signature() {
    super::install_surfaces();
    // tclsh 8.4.20-9.1.0: `::tcl::OptProc` needs `package require opt`;
    // after it `info args greet` is `args`.
    let src = "package require opt\n::tcl::OptProc greet {child -use -display} { return $child }\ngreet foo\n";
    let analysis = analyse(src);
    // Line 1 — cursor on "greet" right after `::tcl::OptProc` (col 15).
    let decl = hover(src, 1, 15, &analysis, None).expect("hover on decl");
    assert!(
        decl.value.contains("greet") && decl.value.contains("args"),
        "{}",
        decl.value
    );
    // Line 2 — cursor on the `greet foo` call site (col 0).
    let call = hover(src, 2, 0, &analysis, None).expect("hover on call site");
    assert_eq!(decl.value, call.value, "decl and call site must agree");
}

#[test]
fn hover_unqualified_call_prefers_callers_namespace_proc() {
    super::install_surfaces();
    // Two namespaces each define `helper`; hovering the unqualified call
    // inside ::b must surface ::b::helper — the current namespace
    // resolves before global, never a sibling namespace.
    let src = "namespace eval a {\n    proc helper {x} { return 1 }\n}\nnamespace eval b {\n    proc helper {y} { return 2 }\n    helper 5\n}\n";
    let analysis = analyse(src);
    let h = hover(src, 5, 6, &analysis, None).expect("hover on namespaced call");
    assert!(h.value.contains("proc ::b::helper {y}"), "{}", h.value);
}

#[test]
fn fp_argument_word_sharing_a_procs_name_does_not_hover_that_proc() {
    super::install_surfaces();
    // FP guard — `dump` is `anotherproc`'s first argument, never a
    // command, so rendering `proc ::dump`'s signature there is a wrong
    // answer.
    let src = "proc anotherproc {a b} { return $a }\nproc dump {x} { return $x }\nproc caller {} {\n    return [anotherproc dump 5]\n}\n";
    let analysis = analyse(src);
    let h = hover(src, 3, 24, &analysis, None);
    assert!(
        h.is_none_or(|hv| !hv.value.contains("proc ::dump")),
        "an argument word must not hover as a command"
    );
}

#[test]
fn hover_on_a_channel_handler_word_lists_its_protocol() {
    super::install_surfaces();
    let src = "proc rc {cmd id args} {return}\nset c [chan create read rc]\n";
    let analysis = analyse(src);
    let (line, column) = position_of(src, "rc]");
    let h = hover(src, line, column, &analysis, None).expect("hover on the handler word");
    assert!(h.value.contains("Reflected channel handler"), "{}", h.value);
    assert!(
        h.value.contains("`initialize channel mode` (required)"),
        "{}",
        h.value
    );
    assert!(!h.value.contains("truncate"), "{}", h.value);
}

#[test]
fn tp_resolved_indirect_head_hovers_the_command_it_reaches() {
    super::install_surfaces();
    // TP — hover's half: the `${ns}::setdef` head carries
    // no written command name, so only the analyser's own resolution
    // can answer, and it must not lose to a same-named decoy.
    let src = "namespace eval ::tc { proc setdef {a} { return $a } }\nnamespace eval ::other { proc setdef {b c} { return $b } }\nset ns ::tc\n${ns}::setdef\n";
    let analysis = analyse(src);
    let h = hover(src, 3, 7, &analysis, None).expect("hover on the indirect head");
    assert!(
        h.value.contains("::tc::setdef"),
        "must describe ::tc::setdef, not the ::other decoy: {}",
        h.value
    );
}

#[test]
fn consumed_procedure_name_hover_uses_its_lookup_receipt() {
    super::install_surfaces();
    let source = "proc target {} {return OK}\ninfo args target\nrename target moved\nmoved\n";
    let analysis = analyse(source);
    for needle in ["info args target", "rename target"] {
        let offset = source.find(needle).unwrap() + needle.rfind("target").unwrap();
        let pos = tcl_lexer::LineIndex::new(source)
            .position_at_utf16(u32::try_from(offset).unwrap(), source);
        let result = hover(source, pos.line, pos.character.get(), &analysis, None)
            .expect("hover on a consumed procedure name");
        assert!(result.value.contains("proc ::target"), "{}", result.value);
    }
}

#[test]
fn proc_hover_formats_default_parameter_through_the_provider() {
    super::install_surfaces();
    let source = "proc greet {{name world}} { puts $name }\n";
    let analysis = analyse(source);
    let result = hover(source, 0, 6, &analysis, None).expect("procedure hover");
    assert!(result.value.contains("{name world}"), "{}", result.value);
}

fn pos_of(source: &str, needle: &str, occurrence: usize) -> (u32, u32) {
    let offset = source
        .match_indices(needle)
        .nth(occurrence.checked_sub(1).expect("one-based occurrence"))
        .expect("cursor text")
        .0;
    let before = &source[..offset];
    let line = u32::try_from(before.bytes().filter(|byte| *byte == b'\n').count()).unwrap();
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let character = u32::try_from(before[line_start..].encode_utf16().count()).unwrap();
    (line, character)
}

#[test]
fn hover_on_class_name_returns_metaclass_signature() {
    super::install_surfaces();
    let source = "oo::class create Greeter {}\n";
    let analysis = analyse(source);
    let result = hover(source, 0, 18, &analysis, None).expect("class-name hover");
    assert!(result.value.contains("Greeter"), "{}", result.value);
    assert!(
        result.value.contains("oo::class create"),
        "{}",
        result.value
    );
}

#[test]
fn class_hover_lists_methods_alphabetically() {
    super::install_surfaces();
    let source = "oo::class create Foo {\n    method beta {} {}\n    method alpha {} {}\n}\n";
    let analysis = analyse(source);
    let result = hover(source, 0, 18, &analysis, None).expect("class hover");
    let alpha = result.value.find("alpha").expect("alpha method in hover");
    let beta = result.value.find("beta").expect("beta method in hover");
    assert!(alpha < beta, "expected alpha before beta: {}", result.value);
}

#[test]
fn class_hover_shows_mro_and_subclasses() {
    super::install_surfaces();
    let source = "oo::class create A {}\noo::class create B {\n    superclass A\n}\noo::class create C {\n    superclass B\n}\n";
    let analysis = analyse(source);
    let result = hover(source, 1, 18, &analysis, None).expect("class hover");
    assert!(result.value.contains("**MRO**"), "{}", result.value);
    assert!(result.value.contains("::B → ::A"), "{}", result.value);
    assert!(
        result.value.contains("**Subclasses**") && result.value.contains("::C"),
        "{}",
        result.value
    );
}

#[test]
fn class_hover_disambiguates_same_name_across_namespaces() {
    super::install_surfaces();
    let source = "namespace eval A {\n    oo::class create Shape {}\n    oo::class create Circle {\n        superclass Shape\n    }\n}\nnamespace eval B {\n    oo::class create Shape {}\n    oo::class create Square {\n        superclass Shape\n    }\n}\n";
    let analysis = analyse(source);
    let registry = tcl_registry::CommandRegistry::build_default();
    let (line, character) = pos_of(source, "Shape", 2);
    let result = hover(source, line, character, &analysis, Some(registry.facts())).expect("hover");
    assert!(result.value.contains("::A::Shape"), "{}", result.value);
    assert!(result.value.contains("::A::Circle"), "{}", result.value);
    assert!(!result.value.contains("::B::Shape"), "{}", result.value);
    assert!(!result.value.contains("::B::Square"), "{}", result.value);
}

#[test]
fn builtin_hover_omits_requires_for_core_command() {
    super::install_surfaces();
    // A core built-in (`lindex`) needs no package — no hint.
    let src = "lindex $l 0\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    let h = hover(src, 0, 2, &analysis, Some(registry.facts())).expect("hover");
    assert!(!h.value.contains("**Requires**"), "{}", h.value);
}

#[test]
fn hover_fires_for_builtin_command_with_registry() {
    super::install_surfaces();
    let src = "puts hello\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let registry = tcl_registry::CommandRegistry::build_default();
    let h = hover(src, 0, 2, &analysis, Some(registry.facts())).expect("hover");
    assert!(h.value.contains("built-in command"), "{}", h.value);
}

#[test]
fn builtin_hover_shows_requires_when_package_not_imported() {
    super::install_surfaces();
    // `http::geturl` needs `package require http`; without the
    // import the hover appends the **Requires** line.
    let src = "http::geturl $url\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    let h = hover(src, 0, 6, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        h.value.contains("**Requires**: `package require http`"),
        "{}",
        h.value
    );
}

#[test]
fn builtin_hover_resolves_imported_command() {
    super::install_surfaces();
    // A bare command imported into the global scope resolves
    // to its qualified spec — hovering `test` after `namespace import
    // ::tcltest::*` surfaces the `tcltest::test` documentation.
    let src = "namespace import ::tcltest::*\ntest t-1 {desc} -body { set x 1 } -result 1\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    let h = hover(src, 1, 2, &analysis, Some(registry.facts())).expect("hover on bare `test`");
    assert!(
        h.value.contains("tcltest::test"),
        "bare imported `test` must hover as tcltest::test: {}",
        h.value
    );
}

#[test]
fn builtin_hover_omits_requires_when_package_imported() {
    super::install_surfaces();
    // With `package require http` present, the hint is suppressed.
    let src = "package require http\nhttp::geturl $url\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    let h = hover(src, 1, 6, &analysis, Some(registry.facts())).expect("hover");
    assert!(!h.value.contains("**Requires**"), "{}", h.value);
}

#[test]
fn builtin_hover_ignores_nested_namespace_import() {
    super::install_surfaces();
    // An import made inside `namespace eval ns { … }` is not in scope at top
    // level, so hovering a bare top-level `test` must NOT resolve to
    // tcltest::test (mirrors the analyser's scope rule).
    let src = "namespace eval ns { namespace import ::tcltest::* }\ntest t-1 {desc}\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    // `test` is on line 1 (top level) — out of the `ns` import's scope.
    assert!(
        hover(src, 1, 2, &analysis, Some(registry.facts())).is_none(),
        "a nested-namespace import must not resolve a top-level bare `test`",
    );
}

#[test]
fn builtin_hover_ignores_import_after_cursor() {
    super::install_surfaces();
    // Source order: hovering a `test` that appears *before* the
    // `namespace import` must not resolve — the import is not yet in effect.
    let src = "test t-1 {desc}\nnamespace import ::tcltest::*\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    assert!(
        hover(src, 0, 2, &analysis, Some(registry.facts())).is_none(),
        "an import after the cursor must not retroactively resolve `test`",
    );
}

#[test]
fn hover_fires_for_subcommand_with_registry() {
    super::install_surfaces();
    let src = "string length $name\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let registry = tcl_registry::CommandRegistry::build_default();
    let h = hover(src, 0, 10, &analysis, Some(registry.facts())).expect("hover");
    assert!(h.value.contains("subcommand"), "{}", h.value);
}

#[test]
fn builtin_hover_bare_test_without_import_is_none() {
    super::install_surfaces();
    // Control: without an import, a bare `test` is not a known command.
    let src = "test t-1 {desc}\n";
    let analysis = analyse(src);
    let registry = tcl_registry::CommandRegistry::build_default();
    assert!(hover(src, 0, 0, &analysis, Some(registry.facts())).is_none());
}

#[test]
fn subcommand_hover_surfaces_for_string_length() {
    super::install_surfaces();
    let source = "string length $name\n";
    let analysis = analyse(source);
    let result = hover(source, 0, 10, &analysis, None).expect("subcommand hover");
    assert!(result.value.contains("`string length`"), "{}", result.value);
    assert!(result.value.contains("subcommand"), "{}", result.value);
}

#[test]
fn tp_the_command_head_beside_that_argument_still_hovers() {
    super::install_surfaces();
    let source = "proc anotherproc {a b} { return $a }\nproc dump {x} { return $x }\nproc caller {} {\n    return [anotherproc dump 5]\n}\n";
    let analysis = analyse(source);
    let result = hover(source, 3, 12, &analysis, None).expect("hover on the call head");
    assert!(
        result.value.contains("proc ::anotherproc"),
        "{}",
        result.value
    );
}

#[test]
fn original_property_hover_does_not_invent_a_shadowed_definer() {
    super::install_surfaces();
    let unavailable = "oo::configurable create C {property size}";
    let tcl86 = analyse(unavailable);
    assert_eq!(tcl86.original_class_declarations().count(), 0);
    assert!(
        !hover(unavailable, 0, 36, &tcl86, None)
            .is_some_and(|hover| hover.value.contains("**property**"))
    );
    let source = "proc oo::configurable args {}\noo::configurable create C {property size}\n";
    let analysis = analyse_for(source, "tcl9.0");
    assert_eq!(analysis.original_class_declarations().count(), 0);
    assert!(
        !hover(source, 1, 37, &analysis, None)
            .is_some_and(|hover| hover.value.contains("**property**"))
    );
}

#[test]
fn hover_returns_none_for_out_of_range_line() {
    super::install_surfaces();
    let src = "proc foo {} {}\n";
    let analysis = analyse(src);
    assert!(hover(src, 99, 0, &analysis, None).is_none());
}

#[test]
fn hover_on_unknown_word_returns_none() {
    super::install_surfaces();
    let src = "puts hello\n";
    let analysis = analyse(src);
    // Cursor on "hello" — not a proc / class / var, so None.
    // (`puts` is a builtin and isn't in `all_procs` either.)
    assert!(hover(src, 0, 6, &analysis, None).is_none());
}

#[test]
fn hover_fires_for_ip_address_word() {
    super::install_surfaces();
    let src = "set host 10.0.0.1\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    // Cursor on `10.0.0.1`.
    let h = hover(src, 0, 11, &analysis, None).expect("hover");
    assert!(h.value.contains("IPv4 address"), "{}", h.value);
}

#[test]
fn qualified_symbol_hover_matches_the_in_document_rendering() {
    super::install_surfaces();
    let source = "namespace eval ::math {}\nnamespace eval ::geo {}\nproc ::math::zzqfrobnicate {val args} { return $val }\noo::class create ::geo::Plane {\n    method fly {} {}\n}\n";
    let analysis = analyse(source);
    for (name, needle) in [
        ("::math::zzqfrobnicate", "zzqfrobnicate"),
        ("::geo::Plane", "::geo::Plane"),
    ] {
        let expected = qualified_symbol_hover(&analysis, name).expect("qualified hover");
        let (line, character) = position_of(source, needle);
        let actual = hover(source, line, character, &analysis, None).expect("in-document hover");
        assert_eq!(actual.value, expected.value);
    }
    assert!(qualified_symbol_hover(&analysis, "::math::nosuchthing").is_none());
    assert!(qualified_symbol_hover(&analysis, "zzqfrobnicate").is_none());
}

#[test]
fn class_member_hover_resolves_when_class_extended_via_separate_oo_define() {
    super::install_surfaces();
    // `Gadget` is created via `oo::class create` with no body; the
    // `link`, the linked method, and the bareword call site that depends
    // on it are all added via a *separate*, later `oo::define Gadget
    // { ... }` block — the `ticklecharts::chart` shape. Hover on
    // the bareword `Helper` call must still resolve — the cursor sits
    // inside that separate block, which `class_member_hover_text`'s
    // `enclosing_class_at` containment check must recognise as part of
    // `Gadget`'s body too, not just the original creation block.
    let src = "oo::class create Gadget {\n    variable _x\n}\noo::define Gadget {\n    constructor {} { link Helper }\n    method Helper {} { return hi }\n    method Caller {} { Helper }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0");
    // Line 6: `    method Caller {} { Helper }` — cursor on the bareword
    // `Helper` call (col 23).
    let h = hover(src, 6, 23, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("Gadget::Helper"), "{}", h.value);
}

#[test]
fn hover_on_self_method_call_site_resolves() {
    super::install_surfaces();
    // TP — `self method make {n} {...}` records into `class_methods`,
    // and `Widget make gadget`'s bare class-command receiver resolves
    // against it, so hover on the call site works end-to-end.
    let src = "oo::class create Widget {\n    self method make {n} { return \"made $n\" }\n}\nWidget make gadget\n";
    let analysis = analyse(src);
    // Cursor on `make` in `Widget make gadget` (line 3, col 8).
    let h = hover(src, 3, 8, &analysis, None).expect("expected hover for self-method call");
    assert!(h.value.contains("classmethod"), "{}", h.value);
    assert!(h.value.contains("Widget::make"), "{}", h.value);
}

#[test]
fn member_declaration_hover_notes_an_override() {
    super::install_surfaces();
    // TP — the declaration renders the same MRO note a call site does,
    // so the two descriptions of one member cannot disagree.
    let src = "oo::class create Base {\n    method run {} { return base }\n}\noo::class create Derived {\n    superclass Base\n    method run {} { return derived }\n}\n";
    let analysis = analyse(src);
    let h = hover(src, 5, 12, &analysis, None).expect("hover");
    assert!(h.value.contains("::Derived::run"), "{}", h.value);
    assert!(h.value.contains("Base"), "MRO note expected: {}", h.value);
}

#[test]
fn class_member_hover_fires_for_constructor_keyword() {
    super::install_surfaces();
    let src = "oo::class create C {\n    constructor {arg} {}\n    method touch_ctor {} { constructor }\n}\n";
    let analysis = analyse(src);
    let h = hover(src, 2, 27, &analysis, None).expect("hover");
    assert!(h.value.contains("constructor"), "{}", h.value);
    // Class qualified name is `::C`.
    assert!(h.value.contains("::C"), "{}", h.value);
}

#[test]
fn method_hover_notes_inheritance_and_override() {
    super::install_surfaces();
    let source = "oo::class create A {\n    method greet {} {}\n}\noo::class create B {\n    superclass A\n    method greet {} {}\n}\noo::class create C {\n    superclass A\n    method call {} { my greet }\n}\n";
    let analysis = analyse(source);
    let (line, character) = pos_of(source, "greet", 2);
    let over = hover(source, line, character, &analysis, None).expect("override hover");
    assert!(
        over.value.contains("overrides") && over.value.contains("::A::greet"),
        "{}",
        over.value
    );
}

#[test]
fn obj_method_hover_fires_for_bareword_widget() {
    super::install_surfaces();
    let reg = tcl_registry::CommandRegistry::build_default();
    let src = "package require Tk\nttk::treeview .t\n.t instate {selected} {}\n";
    let analysis = analyse(src);
    // Line 2 `.t instate …` — cursor on `instate` (col 3).
    let h = hover(src, 2, 3, &analysis, Some(reg.facts())).expect("hover");
    assert!(h.value.contains("ttk::treeview instate"), "{}", h.value);
}

#[test]
fn class_member_hover_two_element_link_alias_notes_the_real_target() {
    super::install_surfaces();
    // C9's two-field link keeps the alias distinct from its target member.
    let src = "oo::class create C {\n    constructor {} { link {shortcut realMethod} }\n    method realMethod {x} { return $x }\n    method bar {} { return [shortcut 42] }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0");
    // Line 3: `    method bar {} { return [shortcut 42] }` — col 28
    // lands on the `s` of `shortcut`.
    let h = hover(src, 3, 28, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("C::realMethod"), "{}", h.value);
    assert!(h.value.contains("linked from `shortcut`"), "{}", h.value);
}

#[test]
fn member_declaration_hover_resolves_in_a_reopening_oo_define_block() {
    super::install_surfaces();
    // TP — the SpiceGenTcl
    // `generalClasses.tcl`: `oo::configurable create Parameter { … }`
    // then a separate `oo::define Parameter { method <WriteProp-value>
    // … }`).  tclsh 9.0.4 dispatches `$f reopened hi` to the reopened
    // block's method, so it is every bit `Foo`'s own member and must
    // hover identically to one written in the creation block.
    let src = "oo::class create Foo {\n    method plain {} { return plain }\n}\noo::define Foo {\n    method reopened {val} { return $val }\n}\n";
    let analysis = analyse(src);
    // Line 4, col 13 — inside `reopened`, in the reopening block.
    let h = hover(src, 4, 13, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("::Foo::reopened"), "{}", h.value);
    assert!(h.value.contains("1 param"), "{}", h.value);
}

#[test]
fn obj_method_hover_fires_for_known_instance() {
    super::install_surfaces();
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\n";
    let analysis = analyse(src);
    // Line 4 `$d bark` — cursor on `bark` (col 3).
    let h = hover(src, 4, 3, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("::Dog::bark"), "{}", h.value);
}

#[test]
fn obj_method_hover_none_for_widget_without_registry() {
    super::install_surfaces();
    let src = "ttk::treeview .t\n.t instate {selected} {}\n";
    let analysis = analyse(src);
    assert!(hover(src, 1, 3, &analysis, None).is_none());
}

#[test]
fn member_declaration_hover_resolves_in_the_creation_block() {
    super::install_surfaces();
    // TP — the baseline: `method plain` hovers at its own name token.
    let src = "oo::class create Foo {\n    method plain {a} { return $a }\n}\n";
    let analysis = analyse(src);
    // Line 1, col 13 — inside `plain`.
    let h = hover(src, 1, 13, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("::Foo::plain"), "{}", h.value);
    assert!(h.value.contains("1 param"), "{}", h.value);
}

#[test]
fn obj_method_hover_none_for_unknown_instance() {
    super::install_surfaces();
    let src = "oo::class create Dog {\n    method bark {} {}\n}\n$x bark\n";
    let analysis = analyse(src);
    // `x` has no recorded class — no hover.
    assert!(hover(src, 3, 3, &analysis, None).is_none());
}

#[test]
fn class_member_hover_bare_sibling_method_without_link_abstains() {
    super::install_surfaces();
    // FP — a bareword sibling method call is NOT
    // actually reachable from another method's body unless `link`
    // exposed it that way; real tclsh: "invalid command name". Must
    // abstain rather than falsely resolve.
    let src = "oo::class create C {\n    method greet {who} {}\n    method twice {} { greet ; greet }\n}\n";
    let analysis = analyse(src);
    // Cursor on the first `greet` invocation (line 2, col 22).
    assert!(hover(src, 2, 22, &analysis, None).is_none());
}

#[test]
fn obj_method_hover_fires_for_a_literal_foreach_installed_method() {
    super::install_surfaces();
    // The member's name comes from the loop's own literal
    // list, not a written `method NAME` word, but a call site must
    // still resolve to a hover — go-to-definition and hover share the
    // same member table this walk populates.
    let src = concat!(
        "oo::class create Widget {\n",
        "    foreach m {alpha beta gamma} {\n",
        "        method $m {args} { return $args }\n",
        "    }\n",
        "}\n",
        "set d [Widget new]\n",
        "$d alpha\n",
    );
    let analysis = analyse(src);
    // Line 6 `$d alpha` — cursor on `alpha` (col 3).
    let h = hover(src, 6, 3, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("::Widget::alpha"), "{}", h.value);
}

#[test]
fn class_member_hover_linked_sibling_classmethod_resolves() {
    super::install_surfaces();
    // C9's link retains the selected classmethod's member side.
    let src = "oo::class create C {\n    constructor {} { link factory }\n    classmethod factory {} {}\n    method use {} { factory }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0");
    // Line 3: `    method use {} { factory }` — same text/col as the
    // un-linked test above, one line further down.
    let h = hover(src, 3, 20, &analysis, None).expect("hover");
    assert!(h.value.contains("**classmethod**"), "{}", h.value);
    assert!(h.value.contains("C::factory"), "{}", h.value);
}

#[test]
fn my_dispatch_hover_resolves_a_plain_call_in_a_single_block_class() {
    super::install_surfaces();
    // Explicit self-dispatch selects its member without a bareword link.
    let src = "oo::class create geo::Plane {\n    method GetType {} { return Plane }\n    method WhichAmI {} { return [my GetType] }\n}\n";
    let analysis = analyse(src);
    // Line 2: `    method WhichAmI {} { return [my GetType] }` — cursor
    // on `GetType` inside `my GetType` (col 38).
    let h = hover(src, 2, 38, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("::geo::Plane::GetType"), "{}", h.value);
}

#[test]
fn class_member_hover_bare_sibling_classmethod_without_link_abstains() {
    super::install_surfaces();
    // FP — same shape as the method case above,
    // for `classmethod`.
    let src =
        "oo::class create C {\n    classmethod factory {} {}\n    method use {} { factory }\n}\n";
    let analysis = analyse(src);
    assert!(hover(src, 2, 20, &analysis, None).is_none());
}

#[test]
fn my_dispatch_hover_resolves_when_class_extended_via_separate_oo_define() {
    super::install_surfaces();
    // TP — the two-block `oo::class create` + separate `oo::define`
    // pattern (constructor in `create`, every method including the
    // dispatched-on one in a later `define`), exercised here for hover
    // specifically; definition and references have their own tests for
    // the same shape.
    let src = "oo::class create geo::Plane {\n    constructor {args} {}\n}\noo::define geo::Plane {\n    method GetType {} { return Plane }\n    method WhichAmI {} { return [my GetType] }\n}\n";
    let analysis = analyse(src);
    // Line 5: `    method WhichAmI {} { return [my GetType] }` — cursor
    // on `GetType` inside `my GetType` (col 38).
    let h = hover(src, 5, 38, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("::geo::Plane::GetType"), "{}", h.value);
}

#[test]
fn obj_method_hover_fires_for_var_captured_widget() {
    super::install_surfaces();
    let reg = tcl_registry::CommandRegistry::build_default();
    let src = "package require Tk\nset lb [listbox .l]\n$lb curselection\n";
    let analysis = analyse(src);
    // Line 2 `$lb curselection` — cursor on `curselection` (col 4).
    let h = hover(src, 2, 4, &analysis, Some(reg.facts())).expect("hover");
    assert!(h.value.contains("listbox curselection"), "{}", h.value);
}

#[test]
fn class_member_hover_linked_sibling_method_resolves() {
    super::install_surfaces();
    // C9's selected link schema couples the alias and target name.
    let src = "oo::class create C {\n    constructor {} { link greet }\n    method greet {who} {}\n    method twice {} { greet ; greet }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0");
    // Line 3: `    method twice {} { greet ; greet }` — same text/col
    // as the un-linked test above, one line further down.
    let h = hover(src, 3, 22, &analysis, None).expect("hover");
    assert!(h.value.contains("**method**"), "{}", h.value);
    assert!(h.value.contains("C::greet"), "{}", h.value);
    assert!(h.value.contains("1 param"), "{}", h.value);
    assert!(!h.value.contains("linked from"), "{}", h.value);
}

#[test]
fn member_declaration_hover_covers_classmethods_and_properties() {
    super::install_surfaces();
    // TP — the other two member tables render with their own labels.
    let src = "oo::configurable create C {\n    property size\n    self method make {n} { return $n }\n}\n";
    let analysis = analyse_for(src, "tcl9.0");
    let prop = hover(src, 1, 15, &analysis, None).expect("property hover");
    assert!(prop.value.contains("**property**"), "{}", prop.value);
    assert!(prop.value.contains("::C::size"), "{}", prop.value);
    let cm = hover(src, 2, 19, &analysis, None).expect("classmethod hover");
    assert!(cm.value.contains("**classmethod**"), "{}", cm.value);
    assert!(cm.value.contains("::C::make"), "{}", cm.value);
}

#[test]
fn member_declaration_hover_abstains_outside_a_class_body() {
    super::install_surfaces();
    // TN — a proc whose name happens to match a method of some class in
    // the file must not borrow that class's member hover.
    let src =
        "oo::class create Foo {\n    method plain {} { return 1 }\n}\nproc plain {} { return 2 }\n";
    let analysis = analyse(src);
    let h = hover(src, 3, 6, &analysis, None).expect("proc hover");
    assert!(
        !h.value.contains("**method**"),
        "the proc, not Foo's method: {}",
        h.value
    );
}

#[test]
fn class_member_hover_skipped_outside_class_body() {
    super::install_surfaces();
    let src = "oo::class create C {\n    method greet {} {}\n}\ngreet\n";
    let analysis = analyse(src);
    // Cursor on the bare `greet` outside the class body.
    // No proc / class / method match — should return None.
    assert!(hover(src, 3, 2, &analysis, None).is_none());
}

#[test]
fn member_declaration_hover_does_not_fire_on_a_same_named_word_elsewhere() {
    super::install_surfaces();
    // FP guard — only the declaration's own name token hovers as the
    // member.  A same-spelled *data* word inside a method body is not a
    // member reference, and must keep falling through the tier order
    // (here: to nothing at all).
    let src = "oo::class create Foo {\n    method plain {} { return plain }\n}\n";
    let analysis = analyse(src);
    // Line 1, col 30 — the bareword `plain` in `return plain`, which is
    // a value, not a call (an un-linked sibling name is not callable).
    assert!(hover(src, 1, 30, &analysis, None).is_none());
}

#[test]
fn my_dispatch_hover_abstains_for_an_undefined_method() {
    super::install_surfaces();
    // TN — `my` dispatching to a method the class genuinely doesn't
    // have must not fabricate a hover.
    let src = "oo::class create C {\n    method twice {} { return [my nope] }\n}\n";
    let analysis = analyse(src);
    // Line 1, cursor on `nope` inside `my nope` (col 34).
    assert!(hover(src, 1, 34, &analysis, None).is_none());
}

#[test]
fn widget_method_hover_follows_the_resolved_tk_lifecycle() {
    super::install_surfaces();
    // ttk::treeview's `current` instance method is introduced by Tk 9.1.
    // The registry lookup is the only method-specific input here, so this
    // proves an older profile cannot render an impossible method hover.
    let src = "package require Tk\nttk::treeview .tree\n.tree current\n";
    for (dialect, expected) in [("tcl9.0", false), ("tcl9.1", true)] {
        let analysis = analyse_for(src, dialect);
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let hover = hover_with_profile(src, 2, 6, &analysis, Some(registry.facts()), profile);
        assert_eq!(
            hover.is_some(),
            expected,
            "ttk::treeview current hover under {dialect}: {hover:?}"
        );
    }

    // A document's unconditional package require can raise the profile
    // floor. The request-time hover path passes that explicit package
    // floor to the same registry lookup instead of baking Tk knowledge
    // into the provider.
    let raised = "package require Tk 9.1\nttk::treeview .tree\n.tree current\n";
    let raised_analysis = analyse_for(raised, "tcl9.0");
    let tcl90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let raised_hover = hover_with_profile(
        raised,
        2,
        6,
        &raised_analysis,
        Some(
            tcl_registry::model::ingress::static_context_for("tcl9.0")
                .commands()
                .facts(),
        ),
        tcl90,
    );
    assert!(
        raised_hover.is_some(),
        "an explicit Tk 9.1 floor must expose current: {raised_hover:?}"
    );
}

#[test]
fn hover_fires_for_sprintf_specifier() {
    super::install_surfaces();
    let src = "format {%d items} $count\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let h = hover(src, 0, 10, &analysis, None).expect("hover");
    assert!(
        h.value.contains("Format string"),
        "expected sprintf hover, got: {value}",
        value = h.value,
    );
}

#[test]
fn hover_fires_for_binary_specifier() {
    super::install_surfaces();
    let src = "binary format {a4 i} val\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let h = hover(src, 0, 17, &analysis, None).expect("hover");
    assert!(h.value.contains("binary format"), "{}", h.value);
}

#[test]
fn hover_fires_for_bare_binary_format_specifier() {
    super::install_surfaces();
    // Tcl accepts an unquoted format word.  The registry identifies it as
    // the `FormatString`; hover must not require braces or quotes.
    let src = "binary format c2s value\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let h = hover(src, 0, 15, &analysis, None).expect("hover");
    assert!(h.value.contains("binary format"), "{}", h.value);
}

#[test]
fn hover_fires_for_clock_format_specifier() {
    super::install_surfaces();
    let src = "clock format $time -format {%Y-%m-%d}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    // Cursor inside the format literal.
    let h = hover(src, 0, 30, &analysis, None).expect("hover");
    assert!(
        h.value.contains("Clock format string"),
        "expected clock hover, got: {value}",
        value = h.value,
    );
}

#[test]
fn binary_scan_hover_uses_variable_names_from_parsed_words() {
    super::install_surfaces();
    let source = "binary scan $buf \"cI\" byte word\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new()
        .analyse(source, "tcl8.6")
        .clone();
    let column = u32::try_from(source.find("cI").expect("format word")).unwrap();
    let hover = hover(source, 0, column, &analysis, None).expect("binary scan hover");
    assert!(hover.value.contains("binary scan"), "{hover:?}");
    assert!(hover.value.contains("byte"), "{hover:?}");
    assert!(hover.value.contains("word"), "{hover:?}");
}

#[test]
fn hover_fires_for_glob_pattern() {
    super::install_surfaces();
    // Braced glob pattern — single-line literal detection
    // requires `"..."` or `{...}` delimiters.  Bare globs
    // (`glob *.tcl`) fall through to the proc / word
    // lookup; their support lives in the same multi-line
    // / arg-position machinery that other `*-rich`
    // sub-strips defer.
    let src = "glob {*.tcl}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    // Cursor inside the braced pattern.
    let h = hover(src, 0, 8, &analysis, None).expect("hover");
    assert!(h.value.contains("Glob pattern"), "{}", h.value);
}

#[test]
fn hover_fires_for_regsub_backref() {
    super::install_surfaces();
    let src = "regsub foo bar {\\1-baz} out\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let h = hover(src, 0, 18, &analysis, None).expect("hover");
    assert!(h.value.contains("Substitution spec"), "{}", h.value);
}

#[test]
fn hover_fires_for_regex_pattern() {
    super::install_surfaces();
    let src = "regexp {^foo.*$} $line\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    // Cursor inside the pattern literal.
    let h = hover(src, 0, 10, &analysis, None).expect("hover");
    assert!(h.value.contains("Regex pattern"), "{}", h.value);
}

#[test]
fn dynamic_lsearch_option_prefix_does_not_claim_the_following_list_as_glob() {
    super::install_surfaces();
    let src = "lsearch $mode {a b} {a*}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    // `$mode` can evaluate to a value-taking lsearch option. The source
    // shape therefore cannot prove that `{a b}` is the pattern word.
    assert!(hover(src, 0, 16, &analysis, None).is_none());
}

#[test]
fn dynamic_leading_options_abstain_for_pattern_and_regsub_format_hovers() {
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for (src, needle) in [
        ("regexp $mode {a+} $value\n", "a+"),
        ("glob $mode /tmp {*.tcl}\n", "*.tcl"),
        ("regsub $mode {a} $value {\\1}\n", "\\1"),
        ("regsub -c {a} $value {\\1}\n", "\\1"),
        ("regsub -command {a} $value callback\n", "callback"),
    ] {
        let analysis = analyse(src);
        let (line, character) = position_of(src, needle);
        assert!(
            !hover(src, line, character, &analysis, Some(registry.facts())).is_some_and(|found| {
                found.value.contains("Regex pattern")
                    || found.value.contains("Glob pattern")
                    || found.value.contains("Substitution spec")
            }),
            "{src:?}: an unresolved, invalid, or callback-leading layout must not claim {needle:?} as an embedded language",
        );
    }

    let src = "regsub -start $start {a} $value {\\1}\n";
    let analysis = analyse(src);
    let (line, character) = position_of(src, "\\1");
    let found = hover(src, line, character, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        found.value.contains("Substitution spec"),
        "a declared -start value has a fixed width: {}",
        found.value
    );
}

#[test]
fn nested_format_hover_honours_aliases_and_shadowing() {
    super::install_surfaces();
    let aliased = "interp alias {} fmt {} format\nproc p {} { fmt {%06d} 1 }\n";
    let analysis = analyse(aliased);
    let (line, column) = position_of(aliased, "%06d");
    let result = hover(aliased, line, column, &analysis, None).expect("aliased nested format");
    assert!(
        result.value.contains("**Format string**"),
        "{}",
        result.value
    );

    // A same-named proc owns the nested call, so the builtin format
    // grammar must not leak through merely because its spelling matches.
    let shadowed = "proc format {args} {}\nproc p {} { format {%07d} 1 }\n";
    let analysis = analyse(shadowed);
    let (line, column) = position_of(shadowed, "%07d");
    assert!(hover(shadowed, line, column, &analysis, None).is_none());
}

#[test]
fn conditional_pattern_hover_keeps_source_and_method_owners() {
    super::install_surfaces();
    for subject in ["$line", "line"] {
        let source = format!("regexp {{^foo.*$}} {subject}\n");
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(&source, "tcl8.6");
        let selected = hover(&source, 0, 10, &analysis, None).expect("original regex pattern");
        assert!(
            selected.value.contains("Regex pattern"),
            "{}",
            selected.value
        );
        let changed = source.replace("^foo", "^bar");
        assert!(
            hover(&changed, 0, 10, &analysis, None).is_none(),
            "foreign source"
        );
    }
    for source in [
        "proc regexp {args} { return 0 }\nregexp {^foo.*$} $line\n",
        "rename regexp {}\noo::class create regexp {}\nregexp {^foo.*$} $line\n",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        let line = u32::try_from(source.lines().count() - 1).unwrap();
        assert!(
            hover(source, line, 10, &analysis, None)
                .is_none_or(|h| !h.value.contains("Regex pattern")),
            "shadowed command: {source}"
        );
    }
    let source = "oo::class create C {}\nC {^foo.*$} $line\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(
        hover(source, 1, 5, &analysis, None).is_none_or(|h| !h.value.contains("Regex pattern")),
        "OO selector is not a regexp source pattern"
    );
    let unresolved = "oo::class create C {method m {} {}}\nset obj unknown\n$obj m\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(unresolved, "tcl8.6");
    assert!(
        matches!(
            tcl_ide_names::method_symbol::local_candidate(unresolved, &analysis, 2, 5),
            std::ops::ControlFlow::Break(None)
        ),
        "real unknown object selector retains its method refusal"
    );
    assert!(
        hover(unresolved, 2, 5, &analysis, None).is_none(),
        "an unresolved OO selector has no source pattern fallback"
    );
}

#[test]
fn hover_abstains_after_static_rename_moves_builtin_away() {
    super::install_surfaces();
    let src = "rename clock saved\nclock format $time {%Y}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let cursor = u32::try_from(src.find("%Y").unwrap() - src.find('\n').unwrap() - 1).unwrap();
    assert!(hover(src, 1, cursor, &analysis, None).is_none());
}

#[test]
fn hover_abstains_for_local_proc_shadowing_regexp_command() {
    super::install_surfaces();
    let src = "proc regexp {args} { return 0 }\nregexp {^foo$} $line\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    assert!(hover(src, 1, 10, &analysis, None).is_none());
}

#[test]
fn nested_substitution_hover_beats_its_outer_pattern_word() {
    super::install_surfaces();
    let source = "regexp \"[format {%d} 1]\" $value\n";
    let analysis = analyse(source);
    let (line, column) = position_of(source, "%d");
    let result = hover(source, line, column, &analysis, None)
        .expect("format hover inside regexp substitution");
    assert!(
        result.value.contains("**Format string**"),
        "{}",
        result.value
    );
    assert!(
        !result.value.contains("**Regular expression**"),
        "outer regexp incorrectly claimed nested format: {}",
        result.value
    );
}

#[test]
fn hover_uses_lsearchs_registry_selected_pattern_language() {
    super::install_surfaces();
    // `-regexp` changes lsearch's embedded language, while an exact or
    // abbreviated option still shifts list/pattern positions through the
    // registry's OptionSpec grammar.
    let src = "lsearch -regexp {a b} {a+}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    let h = hover(src, 0, 24, &analysis, None).expect("hover");
    assert!(h.value.contains("Regex pattern"), "{}", h.value);
}

#[test]
fn lsearch_pattern_hover_uses_the_documents_profiled_option_set() {
    super::install_surfaces();
    // Tcl 9 makes -str the unique -stride abbreviation. Before 9 it is
    // not an lsearch option, so the preceding -regexp cannot claim the
    // final word as a regex pattern. This reaches the profile-aware
    // PatternArgResolver path, not a command-name hover branch.
    let src = "lsearch -regexp -str 2 {a b} {a+}\n";
    let cursor = u32::try_from(src.rfind("a+").expect("final pattern")).unwrap();
    for (dialect, expected) in [("tcl8.6", false), ("tcl9.0", true)] {
        let mut analyser = tcl_diagnostics::analyser::Analyser::new();
        let analysis = analyser.analyse(src, dialect).clone();
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let found = hover_with_profile(
            src,
            0,
            cursor,
            &analysis,
            Some(tcl_registry::CommandRegistry::build_default().facts()),
            profile,
        );
        assert_eq!(
            found.is_some_and(|hover| hover.value.contains("Regex pattern")),
            expected,
            "{dialect}: profile-filtered lsearch options decide the pattern position"
        );
    }
}

#[test]
fn quoted_case_action_hover_obeys_head_mutations_and_static_list_validation() {
    super::install_surfaces();
    let aliased = "interp alias {} fmt {} format\nswitch $x { a \"fmt {%10d} 1\" }\n";
    let analysis = analyse(aliased);
    let (line, column) = position_of(aliased, "%10d");
    let result = hover(aliased, line, column, &analysis, None).expect("aliased quoted action");
    assert!(
        result.value.contains("**Format string**"),
        "{}",
        result.value
    );

    for source in [
        "rename format saved\nswitch $x { a \"format {%11d} 1\" }\n",
        "set actions { a \"format {%12d} 1\" }\nswitch $x $actions\n",
        "switch $x { a \"format {%13d} 1\" orphan }\n",
    ] {
        let analysis = analyse(source);
        let (line, column) = position_of(source, "%");
        assert!(
            hover(source, line, column, &analysis, None).is_none(),
            "mutated, dynamic, or malformed case list leaked a nested hover: {source}"
        );
    }
}

#[test]
fn hover_uses_effective_registry_identity_after_rename_and_alias() {
    super::install_surfaces();
    let renamed = "rename format local_format\nlocal_format {%Y}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(renamed, "tcl8.6").clone();
    let cursor =
        u32::try_from(renamed.find("%Y").unwrap() - renamed.find('\n').unwrap() - 1).unwrap();
    let h = hover(renamed, 1, cursor, &analysis, None).expect("renamed format hover");
    assert!(h.value.contains("**Format string**"), "{}", h.value);

    let aliased = "interp alias {} local_format {} format\nlocal_format {%Y}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(aliased, "tcl8.6").clone();
    let cursor =
        u32::try_from(aliased.find("%Y").unwrap() - aliased.find('\n').unwrap() - 1).unwrap();
    let h = hover(aliased, 1, cursor, &analysis, None).expect("aliased format hover");
    assert!(h.value.contains("**Format string**"), "{}", h.value);
}

#[test]
fn hover_abstains_for_local_proc_shadowing_format_command() {
    super::install_surfaces();
    let src = "proc clock {args} { return 0 }\nclock format $time {%Y}\n";
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    let analysis = a.analyse(src, "tcl8.6").clone();
    assert!(hover(src, 1, 25, &analysis, None).is_none());
}

#[test]
fn quoted_format_words_use_the_production_hover_path() {
    super::install_surfaces();
    for (source, needle, expected) in [
        (
            "clock format $time -format \"%Y\"\n",
            "%Y",
            "Clock format string",
        ),
        ("format \"%d\" 42\n", "%d", "Format string"),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new()
            .analyse(source, "tcl8.6")
            .clone();
        let column = u32::try_from(source.find(needle).expect("format word")).unwrap();
        let hover = hover(source, 0, column, &analysis, None).expect("format hover");
        assert!(hover.value.contains(expected), "{source:?}: {hover:?}");
    }
}

#[test]
fn pattern_and_format_hover_descend_through_every_registry_executable_region() {
    super::install_surfaces();
    // The cursor offsets deliberately sit in separately nested source
    // slices.  A line-local or re-based walker finds the command but
    // reports against the wrong source position; all must retain the
    // original document's absolute coordinates.
    let cases = [
        (
            "proc p {} { format {%04d} 1 }\n",
            "%04d",
            "**Format string**",
            "tcl8.6",
        ),
        (
            "oo::class create C { method m {} { string match {*needle*} x } }\n",
            "*needle*",
            "**Glob pattern**",
            "tcl8.6",
        ),
        (
            "switch $x { a { format {%03d} 1 } default { puts no } }\n",
            "%03d",
            "**Format string**",
            "tcl8.6",
        ),
        (
            "switch $x { a \"format {%08d} 1\" default { puts no } }\n",
            "%08d",
            "**Format string**",
            "tcl8.6",
        ),
        (
            "expect { -re {ready} \"format {%09d} 1\" }\n",
            "%09d",
            "**Format string**",
            "expect",
        ),
        (
            "apply {{} {format {%02d} 1}}\n",
            "%02d",
            "**Format string**",
            "tcl8.6",
        ),
        (
            "puts [format {%01d} 1]\n",
            "%01d",
            "**Format string**",
            "tcl8.6",
        ),
        (
            "when HTTP_REQUEST { format {%05d} 1 }\n",
            "%05d",
            "**Format string**",
            "f5-irules",
        ),
    ];
    for (source, needle, expected, dialect) in cases {
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(source, dialect).clone();
        let (line, column) = position_of(source, needle);
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let hover = hover_with_profile(source, line, column, &analysis, None, profile)
            .unwrap_or_else(|| panic!("no hover for {dialect}: {source}"));
        assert!(hover.value.contains(expected), "{}", hover.value);
    }
}

#[test]
fn unrelated_quoted_words_have_no_format_hover() {
    super::install_surfaces();
    for source in ["puts \"%Y\"\n", "puts \"%d\"\n"] {
        let analysis = tcl_diagnostics::analyser::Analyser::new()
            .analyse(source, "tcl8.6")
            .clone();
        let column = u32::try_from(source.find('%').expect("quoted word")).unwrap();
        let result = hover(source, 0, column, &analysis, None);
        assert!(
            result
                .as_ref()
                .is_none_or(|hover| !hover.value.contains("Format string")),
            "{source:?}: {result:?}"
        );
    }
}

#[test]
fn hover_explains_a_computed_format_string() {
    super::install_surfaces();
    // A literal `format "%-20s %d" a 1` already explains its
    // specifiers; the lattice proves the same text when it reaches the
    // word through a variable, so the computed spelling must not go
    // blind.
    let registry = tcl_registry::CommandRegistry::build_default();
    let src = "set fmt \"%-20s %d\"\nformat $fmt a 1\n";
    let analysis = analyse(src);
    let (line, character) = position_of(src, "$fmt");
    let found = hover(src, line, character, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        found.value.contains("**Format string** (sprintf-style)"),
        "{}",
        found.value
    );
    assert!(
        found.value.contains("| `%d` | Signed decimal integer |"),
        "{}",
        found.value
    );

    // Negative: an unknown `$fmt` (a bare parameter, never assigned a
    // literal) proves nothing, so the plain variable card shows with no
    // format-string section appended.
    let src = "proc p {fmt} {\n    format $fmt a 1\n}\n";
    let analysis = analyse(src);
    let (line, character) = position_of(src, "$fmt");
    let found = hover(src, line, character, &analysis, Some(registry.facts())).expect("hover");
    assert!(
        found.value.contains("**Variable** `fmt`"),
        "{}",
        found.value
    );
    assert!(
        !found.value.contains("Format string"),
        "an unproven $fmt must not draw a format-string hover: {}",
        found.value
    );
}

#[test]
fn source_documentation_preserves_exact_class_and_method_cards() {
    super::install_surfaces();
    let source = "source lib.tcl\noo::class create Widget {\n    method run {} {return 1}\n}\n";
    let analysis = analyse(source);
    let class = tcl_ide_assist::hover::source_documentation_hover(source, 1, 18, &analysis)
        .expect("class documentation hover");
    assert!(class.value.contains("oo::class create ::Widget"));
    assert!(class.value.contains("run"));
    let method = tcl_ide_assist::hover::source_documentation_hover(source, 2, 12, &analysis)
        .expect("method documentation hover");
    assert!(method.value.contains("run"));
    assert!(method.value.contains("availability depend on execution"));
}

#[test]
fn source_documentation_does_not_borrow_schema_roles_for_variable_substitution() {
    super::install_surfaces();
    let source = "source lib.tcl\nset $missing value\n";
    let analysis = analyse(source);
    let result = hover(source, 1, 7, &analysis, None);
    assert!(result.is_none_or(|card| !card.value.contains("Source documentation")));
    let source = "puts \"$missing\"";
    let analysis = analyse(source);
    let result = hover(source, 0, 9, &analysis, None);
    assert!(result.is_none_or(|card| !card.value.contains("Source documentation")));
}

#[test]
fn source_documentation_keeps_schema_and_root_special_cards_only() {
    super::install_surfaces();
    let source = "source lib.tcl\nset value 1\nputs $value\nputs $::env(PATH)\n";
    let analysis = analyse(source);
    let set = tcl_ide_assist::hover::source_documentation_hover(source, 1, 1, &analysis)
        .expect("set documentation");
    let puts = tcl_ide_assist::hover::source_documentation_hover(source, 2, 1, &analysis)
        .expect("puts documentation");
    let special = tcl_ide_assist::hover::source_documentation_hover(source, 3, 9, &analysis)
        .expect("env documentation");
    assert!(set.value.contains("**`set`**"));
    assert!(puts.value.contains("**`puts`**"));
    assert!(puts.value.contains("command availability is unresolved"));
    assert!(special.value.contains("env"));
    assert!(
        special
            .value
            .contains("binding, availability and the current value are unresolved")
    );
    assert!(hover(source, 2, 8, &analysis, None).is_none());
    let stale = source.replace("value 1", "value 2");
    let result = hover(&stale, 1, 1, &analysis, None);
    assert!(result.is_none_or(|card| !card.value.contains("Source documentation")));
}

#[test]
fn source_documentation_withholds_shadowed_and_local_variable_metadata() {
    super::install_surfaces();
    let source = "proc puts args {}\nputs 7\n";
    let analysis = analyse(source);
    let result = hover(source, 1, 1, &analysis, None);
    assert!(result.is_none_or(|card| !card.value.contains("Source documentation")));

    let source = "proc p {env} {puts $env(PATH)}";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("env(PATH)").unwrap() + 1).unwrap();
    let result = hover(source, 0, cursor, &analysis, None);
    assert!(result.is_none_or(|card| !card.value.contains("Source documentation")));

    let source = "set ::auto_index(opaque) {source lib.tcl}; opaque\nputs 7";
    let analysis = analyse(source);
    let result = hover(source, 1, 1, &analysis, None).expect("root puts documentation");
    assert!(result.value.contains("Source documentation"));
    assert!(result.value.contains("command availability is unresolved"));
}

#[test]
fn conditional_native_formal_hover_requires_real_source_formal_owner() {
    super::install_surfaces();
    let source = "proc ::tk::SourceLibFile {file} {\n    namespace eval :: [list source [file join $::tk_library $file.tcl]]\n}\n";
    let analysis = analyse(source);
    let card = hover(source, 0, 26, &analysis, None).expect("conditional parameter hover");
    assert!(card.value.contains("Parameter") && card.value.contains("file"));
    assert!(
        card.value
            .contains("runtime binding and value are unresolved")
    );
    let stale = format!("{source}# changed");
    let result = hover(&stale, 0, 26, &analysis, None);
    assert!(result.is_none_or(|card| !card.value.contains("Parameter")));

    let simple = "proc greetPerson {name {greeting hello}} {return $name}";
    let analysis = analyse(simple);
    let card = hover(simple, 0, 19, &analysis, None).expect("parameter hover");
    assert!(card.value.contains("name"));
}

#[test]
fn counted_method_hover_shows_only_exact_initial_source_declarations() {
    super::install_surfaces();
    let source = r"oo::class create C\uD800 {method m\uD800 {} {}; method m\uD801 {} {}; self method make {} {}; method m\uD800 {} {}}
C\uD800 create obj
obj m\uD800
";
    let analysis = analyse(source);
    for name in [r"m\uD800", r"m\uD801", "make"] {
        for (offset, _) in source
            .match_indices(name)
            .filter(|(offset, _)| *offset < source.find('\n').unwrap())
        {
            let card = hover(source, 0, u32::try_from(offset).unwrap(), &analysis, None).unwrap();
            assert!(
                card.value.contains("**Method source declaration**"),
                "{name}: {}",
                card.value
            );
            assert!(card.value.contains(name));
            assert!(
                card.value
                    .contains("Method availability depends on execution.")
            );
        }
    }
    assert!(
        !hover(source, 2, 4, &analysis, None)
            .is_some_and(|card| card.value.contains("**Method source declaration**"))
    );
    let offset = u32::try_from(source.find(r"m\uD801").unwrap()).unwrap();
    assert!(
        !hover(source, 0, offset + 7, &analysis, None)
            .is_some_and(|card| card.value.contains("**Method source declaration**"))
    );
    assert!(
        !hover(&format!("#{source}"), 0, offset, &analysis, None)
            .is_some_and(|card| card.value.contains("**Method source declaration**"))
    );
}

#[test]
fn class_source_hover_requires_a_live_written_binding() {
    super::install_surfaces();
    for source in [
        "oo::class create C {}\nrename C {}\nC new\n",
        "oo::class create C {}\nrename C {}\nproc C args {}\nC new\n",
    ] {
        let analysis = analyse(source);
        let line = u32::try_from(source.lines().count() - 1).unwrap();
        let card = hover(source, line, 0, &analysis, None);
        assert!(
            card.is_none_or(|hover| !hover.value.contains("**Class declaration**")),
            "{source}"
        );
    }
}

#[test]
fn embedded_pattern_and_format_hovers_follow_document_commands() {
    super::install_surfaces();
    for (source, dialect, needle, heading) in [
        ("format {%04d} 7", "tcl8.6", "%04d", "Format string"),
        (
            "clock scan 2020 -format {%Y}",
            "tcl9.1",
            "%Y",
            "Clock format string",
        ),
        (
            "string match -nocase {a*} $value",
            "tcl8.6",
            "a*",
            "Glob pattern",
        ),
        (
            "lsearch -regexp {a b} {a+}",
            "tcl8.6",
            "a+",
            "Regex pattern",
        ),
    ] {
        let analysis = analyse_for(source, dialect);
        let offset = u32::try_from(source.find(needle).unwrap()).unwrap();
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
        let card = hover(
            source,
            position.line,
            position.character.get(),
            &analysis,
            Some(CommandRegistry::build_default().facts()),
        )
        .unwrap_or_else(|| panic!("missing hover for {source}"));
        assert!(card.value.contains(heading), "{source}: {}", card.value);
    }
}

#[test]
fn embedded_pattern_hover_refuses_dynamic_options_and_shadowed_commands() {
    super::install_surfaces();
    for source in [
        "lsearch $mode {a b} {a+}",
        "proc lsearch args {}; lsearch -regexp {a b} {a+}",
        "proc format args {}; format {%04d} 7",
    ] {
        let analysis = analyse(source);
        let needle = if source.contains("%04d") {
            "%04d"
        } else {
            "a+"
        };
        let offset = u32::try_from(source.find(needle).unwrap()).unwrap();
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
        let card = hover(
            source,
            position.line,
            position.character.get(),
            &analysis,
            Some(CommandRegistry::build_default().facts()),
        );
        assert!(
            card.is_none_or(|card| !card.value.contains("pattern")),
            "{source}"
        );
    }
}

#[test]
fn alias_head_hover_does_not_claim_a_same_named_data_argument() {
    super::install_surfaces();
    let source = "interp alias {} shortcut {} missing; list shortcut";
    let analysis = analyse(source);
    let offset = u32::try_from(source.rfind("shortcut").unwrap()).unwrap();
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    let card = hover(
        source,
        position.line,
        position.character.get(),
        &analysis,
        Some(CommandRegistry::build_default().facts()),
    );
    assert!(card.is_none_or(|card| !card.value.contains("Command alias")));
}

#[path = "hover/original_special_variable_context_tests.rs"]
mod original_special_variable_context_tests;

#[path = "hover/original_math_hover_tests.rs"]
mod original_math_hover_tests;

#[path = "hover/logical_math_source_hover_tests.rs"]
mod logical_math_source_hover_tests;

#[path = "hover/original_vendor_hover_tests.rs"]
mod original_vendor_hover_tests;

#[path = "hover/expression_precedence.rs"]
mod expression_precedence;

#[path = "hover/original_hover_independent_registry_tests.rs"]
mod original_hover_independent_registry_tests;

#[path = "hover/local_logical_hover_source_owner_tests.rs"]
mod local_logical_hover_source_owner_tests;

#[path = "hover/original_registry.rs"]
mod original_registry;

#[path = "hover/builtin_registry.rs"]
mod builtin_registry;

#[path = "hover/foreign_factory.rs"]
mod foreign_factory;

#[path = "hover/qualified_variable.rs"]
mod qualified_variable;

#[path = "hover/format_specifiers.rs"]
mod format_specifiers;

#[path = "hover/ip_addresses.rs"]
mod ip_addresses;

#[path = "hover/irules_events.rs"]
mod irules_events;

#[path = "hover/pattern_syntax.rs"]
mod pattern_syntax;

#[path = "hover/variable_cards.rs"]
mod variable_cards;
