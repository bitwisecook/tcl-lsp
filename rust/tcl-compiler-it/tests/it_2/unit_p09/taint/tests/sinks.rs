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

//! T100, T101 and T103 to T106 sinks: evaluation, channels, sockets, interpreters, double encoding, `open`, `apply` and `subst`.

use super::*;

#[test]
fn original_cross_interp_script_reads_keep_the_tainted_command_word() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    for (source, expected) in [
        (
            "set raw [gets stdin]\ninterp eval $child [list $raw]\n",
            true,
        ),
        (
            "set raw [gets stdin]\ninterp eval $child [list puts $raw]\n",
            false,
        ),
        (
            "set raw [gets stdin]\nset child [interp create]\ninterp eval $child [list $raw]\n",
            true,
        ),
        (
            "set child [interp create]\nset raw [gets stdin]\ninterp eval $child [list $raw]\n",
            true,
        ),
        (
            "set child [interp create]\nset raw [gets stdin]\ninterp eval $child [list puts $raw]\n",
            false,
        ),
        (
            "set child [gets stdin]\ninterp eval $child {puts SAFE}\n",
            false,
        ),
        (
            "set child [interp create]\nset raw [gets stdin]\ninterp eval $child [list puts $raw] $raw\n",
            true,
        ),
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
            source,
            registry.facts(),
            false,
            profile,
        );
        let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), Some(profile));
        let cross_interp: Vec<_> = warnings
            .iter()
            .filter(|warning| warning.code == DiagCode::T105)
            .collect();
        assert_eq!(
            !cross_interp.is_empty(),
            expected,
            "{source:?}: {warnings:?}"
        );
        assert!(
            cross_interp.iter().all(|warning| warning.variable == "raw"),
            "the interpreter path must not impersonate script data: {warnings:?}"
        );
    }
}

#[test]
fn actual_regexp_warning_refuses_missing_and_foreign_source_metadata() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // A retained literal terminator establishes source pattern topology;
    // the original variable read remains unknown, with no observed value.
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = current.commands();
    let (_owner, unit) = retained_warning_unit(
        "set payload [gets stdin]\nregexp -- $payload haystack",
        &current,
    );
    let warnings = find_taint_warnings_for_cu(&unit, registry.facts(), None);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.code == DiagCode::T103 && warning.variable == "payload"),
        "{warnings:?}"
    );
}

#[test]
fn find_taint_warnings_eval_with_tainted_var() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let warnings = source_warnings("set x [gets stdin]\neval $x", &registry, None);
    assert!(
        warnings
            .iter()
            .any(|w| w.code == DiagCode::T100 && w.variable == "x"),
        "expected T100 for tainted $x passed to eval, got {warnings:?}"
    );
}

#[test]
fn t104_ssrf_for_tainted_socket_address() {
    crate::install_surfaces();
    // `socket $x 80` with tainted `$x` → SSRF (T104).
    let sink = call_stmt("socket", &["$x", "80"]);
    let w = warnings_for_tainted_sink(sink, &[("x", 1)]);
    assert!(
        w.iter()
            .any(|w| w.code == DiagCode::T104 && w.variable == "x"),
        "expected T104 for tainted socket address; got {w:?}"
    );
}

#[test]
fn t105_cross_interp_for_tainted_interp_eval() {
    crate::install_surfaces();
    // `interp eval $child $x` with tainted `$x` → cross-interp (T105).
    let sink = call_stmt("interp", &["eval", "$child", "$x"]);
    let w = warnings_for_tainted_sink(sink, &[("x", 1)]);
    let t105 = w
        .iter()
        .find(|w| w.code == DiagCode::T105 && w.variable == "x");
    assert!(t105.is_some(), "expected T105 for interp eval; got {w:?}");
    assert_eq!(t105.unwrap().sink_command, "interp eval");
}

#[test]
fn t105_cross_interp_for_tainted_console_eval() {
    crate::install_surfaces();
    // `console eval $x` with tainted `$x` → cross-interp (T105): the
    // script runs in the separate console interpreter, the same
    // category as `interp eval`.
    let sink = call_stmt("console", &["eval", "$x"]);
    let w = warnings_for_tainted_sink(sink, &[("x", 1)]);
    let t105 = w
        .iter()
        .find(|w| w.code == DiagCode::T105 && w.variable == "x");
    assert!(t105.is_some(), "expected T105 for console eval; got {w:?}");
    assert_eq!(t105.unwrap().sink_command, "console eval");
}

#[test]
fn t105_cross_interp_for_tainted_consoleinterp_eval_and_record() {
    crate::install_surfaces();
    // `consoleinterp eval $x` / `consoleinterp record $x` with tainted
    // `$x` → cross-interp (T105): both cross back into the interpreter
    // the console is attached to.
    for sub in ["eval", "record"] {
        let sink = call_stmt("consoleinterp", &[sub, "$x"]);
        let w = warnings_for_tainted_sink(sink, &[("x", 1)]);
        let t105 = w
            .iter()
            .find(|w| w.code == DiagCode::T105 && w.variable == "x");
        assert!(
            t105.is_some(),
            "expected T105 for consoleinterp {sub}; got {w:?}"
        );
        assert_eq!(t105.unwrap().sink_command, format!("consoleinterp {sub}"));
    }
}

#[test]
fn t106_double_encode_through_uri_encode() {
    crate::install_surfaces();
    // `set y [URI::encode $tainted]` stamps URL_ENCODED on y; passing y
    // back through `URI::encode` double-encodes → T106.
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    let warnings = source_warnings(
        "when HTTP_REQUEST {\n    set x [HTTP::uri]\n    set y [URI::encode $x]\n    URI::encode $y\n}",
        &registry,
        Some(tcl_dialect::DialectProfile::irules()),
    );
    let t106 = warnings
        .iter()
        .find(|w| w.code == DiagCode::T106 && w.variable == "y");
    assert!(
        t106.is_some(),
        "expected T106 double-encode; got {warnings:?}"
    );
    assert!(
        t106.unwrap().message.contains("already URL-encoded"),
        "{:?}",
        t106.unwrap().message
    );
}

/// TP: `puts $tainted` still raises T101 (not T100) end-to-end, now via
/// the registry-driven `taint_output_sink` dispatch in `classify_sink`
/// rather than a hardcoded `command == "puts"` match.
#[test]
fn t101_fires_for_puts_via_registry_driven_dispatch() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let source = "set x [gets stdin]\nputs $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T101),
        "expected T101 for tainted puts, got {warnings:?}",
    );
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T100),
        "puts must not also raise T100, got {warnings:?}",
    );
}

/// TP: `open $tainted` raises T100. A `fileName` argument whose first
/// character is `|` runs the rest of the word as a command pipeline —
/// the same command-injection hazard `exec` carries — so tainted data
/// reaching `open`'s first argument is a code-execution sink exactly
/// like `exec`, not merely a file-I/O one.
#[test]
fn t100_fires_for_open_tainted_filename() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert!(
        registry
            .get("open")
            .expect("open in registry")
            .traits
            .contains(tcl_registry::Traits::TAINT_SINK),
        "open must carry TAINT_SINK in the registry",
    );
    let source = "set x [gets stdin]\nopen $x r\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 for tainted open fileName, got {warnings:?}",
    );
}

/// FP fix / TN: `open /tmp/out $mode` — a *literal* safe fileName with a
/// tainted access-mode argument must not raise T100. Only arg 0 selects a
/// `|`-pipeline; a tainted access mode or octal permissions can never
/// turn a literal path into a command, so `open`'s `taint_code_sink_args
/// = Some(&[0])` gates the sink to the fileName slot alone.
#[test]
fn t100_silent_for_open_tainted_access_mode() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "set mode [gets stdin]\nopen /tmp/out $mode\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T100),
        "a tainted open access mode with a literal fileName must not raise T100, got {warnings:?}",
    );
}

/// TP: `apply $lambda ...` with a tainted lambda (arg 0) raises T100 — the
/// lambda body is executed verbatim, so tainted code in the `func` slot
/// is a genuine code-injection sink.
#[test]
fn t100_fires_for_apply_tainted_lambda() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let source = "set lambda [gets stdin]\napply $lambda 1 2\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 for a tainted apply lambda (arg 0), got {warnings:?}",
    );
}

/// FP fix / TN: `apply {{x} {return $x}} $tainted` — a tainted value
/// passed as an ordinary lambda *argument* (bound to a formal parameter,
/// never re-evaluated as script) must not raise T100. `apply`'s
/// `taint_code_sink_args = Some(&[0])` gates the sink to the `func` slot.
#[test]
fn t100_silent_for_apply_tainted_argument() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "set x [gets stdin]\napply {{a} {return $a}} $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T100),
        "a tainted apply argument (not the lambda) must not raise T100, got {warnings:?}",
    );
}

/// `subst -nocommands -novariables $tainted` runs no script, so it is no
/// code sink. `-nocommands` alone still substitutes variables, and the
/// `[cmd]` in an array index (`$a([cmd])`) runs under every Tcl release.
#[test]
fn t100_for_subst_only_while_variables_or_commands_are_substituted() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    for (switches, fires) in [
        ("-nocommands -novariables", false),
        ("-nocommands", true),
        ("-nocommands -nobackslashes", true),
    ] {
        let source = format!("set x [gets stdin]\nsubst {switches} $x\n");
        let cu = CompilationUnit::build_for(&source, registry.facts(), false)
            .with_interprocedural(registry.facts(), None);
        let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
        assert_eq!(
            warnings.iter().any(|w| w.code == DiagCode::T100),
            fires,
            "subst {switches}: {warnings:?}",
        );
    }
}

/// TP regression: plain `subst $tainted` (no flags) keeps raising T100 —
/// the new sink gate must not suppress the common, genuinely dangerous
/// default-options call.
#[test]
fn t100_fires_for_subst_without_nocommands() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let source = "set x [gets stdin]\nsubst $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 for bare `subst $x`, got {warnings:?}",
    );
}

/// TN: the Tcl 9.1 positive form `-backslashes` alone runs no script.
/// `-variables` does: tclsh 9.1.0 runs the `[cmd]` in `$a([cmd])`.
#[test]
fn t100_silent_for_subst_positive_backslashes_only() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "set x [gets stdin]\nsubst -backslashes $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T100),
        "subst -backslashes (Tcl 9.1 positive form) must not raise T100, got {warnings:?}",
    );
}

/// TP: the Tcl 9.1 positive form *with* `-commands` present stays a sink.
#[test]
fn t100_fires_for_subst_positive_form_with_commands() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let source = "set x [gets stdin]\nsubst -variables -commands $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 for `subst -variables -commands $x`, got {warnings:?}",
    );
}

/// Precision: `eval "prefix" $x "suffix"` underlines only the `$x`
/// argument word (2 characters), not the whole `eval "prefix" $x
/// "suffix"` statement — `tight_arg_span` narrows the highlight to the
/// one argument word that actually carries the tainted value, using the
/// real per-word source spans a compiled `Statement::Call` carries.
///
/// `eval` concatenates its words into one script, so a `;` in `$x` runs a
/// command of its own: with `x` = `a; puts INJECTED; p`, `eval "p" $x "s"`
/// prints `INJECTED` on tclsh 8.4.20 / 8.5.19 / 8.6.18 / 9.0.4 / 9.1.0,
/// while the single `[list puts $x]` operand prints the text once.
#[test]
fn t100_span_is_the_tainted_argument_word_not_the_whole_statement() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    for (release, registry) in release_registries() {
        let source = "proc f {} {\n  set x [gets stdin]\n  eval \"prefix\" $x \"suffix\"\n}\n";
        let cu = CompilationUnit::build_for(source, registry.facts(), false)
            .with_interprocedural(registry.facts(), None);
        let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
        let hit = warnings
            .iter()
            .find(|w| w.code == DiagCode::T100)
            .unwrap_or_else(|| panic!("{release}: expected T100, got {warnings:?}"));
        let text = &source[hit.span.start() as usize..hit.span.end() as usize];
        assert_eq!(
            text, "$x",
            "{release}: expected the tight `$x` argument span, got {text:?} from {hit:?}",
        );
        let quoted = "proc f {} {\n  set x [gets stdin]\n  eval [list puts $x]\n}\n";
        let cu = CompilationUnit::build_for(quoted, registry.facts(), false)
            .with_interprocedural(registry.facts(), None);
        let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
        assert!(
            warnings.iter().all(|w| w.code != DiagCode::T100),
            "{release}: {warnings:?}",
        );
    }
}
