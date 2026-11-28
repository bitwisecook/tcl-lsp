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

//! The destructive-file pass, transform propagation, sanitisers, dialect gating and interprocedural depth.

// W313 destructive-file — the registry `destructive` subcommands (delete /
// rename / mkdir), the `-force`/`--` path skip, multi-path source-order
// determinism, the normalised-but-unguarded softened message, and the
// normalise+`string match` guard suppression. taint.rs does not cover W313.
//
// tclsh: `file delete -force /tmp/td` removes a dir (the `-force` switch and the
// path are real `file delete` args); `file join /base ../x` → `/base/../x` (no
// canonicalisation, so PATH_JOINED ≠ PATH_NORMALISED, does not clear W313).
mod w313_destructive_file {
    use super::super::*;

    #[test]
    fn file_delete_variable_path_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set p [read $fd]\nfile delete $p", D, "W313");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].variable, "p");
        assert_eq!(ws[0].sink_command, "file delete");
    }

    #[test]
    fn file_mkdir_variable_path_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code("set p [read $fd]\nfile mkdir $p", D, "W313");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].sink_command, "file mkdir");
    }

    #[test]
    fn file_rename_variable_path_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `file rename` is a destructive (mutating) op.
        let ws = channel_of_code("set p [read $fd]\nfile rename $p /dest", D, "W313");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert_eq!(ws[0].sink_command, "file rename");
    }

    #[test]
    fn force_flag_skipped_to_reach_path() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `file delete -force $p` — `-force` is a switch; the path arg is
        // still `$p`, so W313 fires on `$p` (not on the flag).
        let ws = channel_of_code("set p [read $fd]\nfile delete -force $p", D, "W313");
        assert!(ws.iter().any(|w| w.variable == "p"));
    }

    #[test]
    fn literal_path_clean() {
        crate::install_surfaces();
        // tclsh: a literal path cannot carry user content → no W313.
        assert_eq!(
            of_code("file delete /tmp/known", D, "W313"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn span_covers_only_the_path_argument() {
        crate::install_surfaces();
        // Range precision: the warning anchors at the dynamic path argument
        // (`$p`), not the whole `file delete …` command — mirroring T102's
        // per-argument targeting.
        // The channel is bound first: tclsh errors on reading an unset variable.
        let src = "set fd stdin\nset p [read $fd]\nfile delete $p";
        let ws = of_code(src, D, "W313");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        let expected = src.rfind("$p").unwrap();
        assert_eq!(
            (ws[0].span.start() as usize, ws[0].span.end() as usize),
            (expected, expected + 2),
            "W313 must cover exactly the `$p` argument, got {:?}",
            ws[0].span
        );
    }

    #[test]
    fn span_covers_first_offending_path_argument_of_rename() {
        crate::install_surfaces();
        // `file rename $a $b` warns once, anchored at the first offending
        // path argument (`$a`), not the statement.
        // The channels are bound first: tclsh errors on reading an unset variable.
        let src =
            "set f1 stdin\nset f2 stdin\nset a [read $f1]\nset b [read $f2]\nfile rename $a $b";
        let ws = of_code(src, D, "W313");
        assert_eq!(ws.len(), 1);
        let expected = src.rfind("$a").unwrap();
        assert_eq!(
            (ws[0].span.start() as usize, ws[0].span.end() as usize),
            (expected, expected + 2),
            "W313 must cover exactly the `$a` argument, got {:?}",
            ws[0].span
        );
    }

    #[test]
    fn span_skips_force_flag_to_the_path_argument() {
        crate::install_surfaces();
        // With `-force` present the anchor is still the *path* argument, not
        // the switch word.
        // The channel is bound first: tclsh errors on reading an unset variable.
        let src = "set fd stdin\nset p [read $fd]\nfile delete -force $p";
        let ws = of_code(src, D, "W313");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        let expected = src.rfind("$p").unwrap();
        assert_eq!(
            (ws[0].span.start() as usize, ws[0].span.end() as usize),
            (expected, expected + 2),
            "W313 must anchor past `-force` at `$p`, got {:?}",
            ws[0].span
        );
    }

    #[test]
    fn first_path_variable_is_deterministic() {
        crate::install_surfaces();
        // `file rename $a $b` — one W313 per statement on the FIRST offending
        // path variable in source order (the `arg_var_names_ordered` determinism
        // guard). `$a` precedes `$b`. The channels are bound first: tclsh errors
        // on reading an unset variable.
        let ws = of_code(
            "set f1 stdin\nset f2 stdin\nset a [read $f1]\nset b [read $f2]\nfile rename $a $b",
            D,
            "W313",
        );
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].variable, "a");
    }

    #[test]
    fn normalised_unguarded_path_softens_message() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // `[file normalize]` proves normalised but not bounded; W313 is not
        // suppressed, only softened — the message asks to verify the directory.
        let ws = channel_of_code(
            "set raw [read $fd]\nset p [file normalize $raw]\nfile delete $p",
            D,
            "W313",
        );
        assert_eq!(ws.len(), 1);
        assert!(ws[0].message.contains("normalised"));
    }

    #[test]
    fn normalised_and_string_match_guarded_suppressed() {
        crate::install_surfaces();
        // PATH_NORMALISED + a `[string match "/safe/*" $p]` branch guard proves
        // the path stays inside the intended directory → W313 suppressed in the
        // guarded block.
        let src = "set raw [read $fd]\nset p [file normalize $raw]\nif {[string match \"/safe/*\" $p]} {\n  file delete $p\n}";
        assert_eq!(
            channel_of_code(src, D, "W313"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        let control = format!("{src}\nfile delete $p");
        assert!(
            channel_of_code(&control, D, "W313")
                .iter()
                .any(|warning| warning.variable == "p"
                    && warning.sink_command.contains("file delete"))
        );
    }

    #[test]
    fn file_join_path_is_not_normalised_still_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `file join /base ../x` → `/base/../x` (a portable concat that
        // does NOT collapse `..`). PATH_JOINED is not PATH_NORMALISED, so a
        // `[file join]`d tainted path still trips W313.
        let ws = channel_of_code(
            "set raw [read $fd]\nset p [file join /base $raw]\nfile delete $p",
            D,
            "W313",
        );
        assert!(ws.iter().any(|w| w.variable == "p"));
    }

    #[test]
    fn file_stat_non_destructive_subcommand_clean() {
        crate::install_surfaces();
        // Tcl requires the channel before the non-destructive read.
        let source = "set p [read $fd]\nfile exists $p";
        assert_eq!(
            channel_of_code(source, D, "W313"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        let control = format!("{source}\nfile delete $p");
        assert!(
            channel_of_code(&control, D, "W313")
                .iter()
                .any(|warning| warning.variable == "p"
                    && warning.sink_command.contains("file delete"))
        );
    }
}

// Transform-colour propagation through copies and interpolation — PATH_JOINED
// (file join), PATH_NORMALISED (file normalize), URL_ENCODED / HTML_ESCAPED
// survive a plain `set y $x` copy but are cleared by interpolation
// (`interpolation_carve_out`). These do NOT suppress T100 (the value still
// reaches a code-execution sink). f5-dialect for URI::/HTML:: sources.
mod transform_propagation {
    use super::super::*;

    #[test]
    fn path_joined_does_not_suppress_t100() {
        crate::install_surfaces();
        // `[file join]` makes a path portable, not eval-safe → T100 still fires.
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code(
            "set raw [read $fd]\nset p [file join /base $raw]\neval $p",
            D,
            "T100",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn url_encoded_copy_then_double_encode_still_detected() {
        crate::install_surfaces();
        // URL_ENCODED survives a plain copy `set b $a`, so re-encoding `$b`
        // double-encodes → T106 (on `$b`, the copy carrying the colour).
        let ws = of_code(
            "set x [HTTP::query]\nset a [URI::encode $x]\nset b $a\nset c [URI::encode $b]",
            IR,
            "T106",
        );
        assert!(ws.iter().any(|w| w.variable == "b"));
    }

    #[test]
    fn html_escaped_interpolation_clears_double_encode() {
        crate::install_surfaces();
        // Interpolation `"<p>${a}</p>"` invalidates HTML_ESCAPED
        // (`interpolation_carve_out`), so passing the interpolated value through
        // HTML::encode is a FRESH encode, not a double-encode → no T106.
        assert_eq!(
            of_code(
                "set x [HTTP::query]\nset a [HTML::encode $x]\nset b \"<p>${a}</p>\"\nset c [HTML::encode $b]",
                IR,
                "T106",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn path_normalised_interpolation_appends_clears_colour() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // `"${norm}/extra"` re-introduces unvalidated structure → PATH_NORMALISED
        // lost, so a `file delete` of the interpolated value is the un-normalised
        // (harder) W313 message, not the softened one.
        let ws = channel_of_code(
            "set raw [read $fd]\nset norm [file normalize $raw]\nset p \"${norm}/x\"\nfile delete $p",
            D,
            "W313",
        );
        assert_eq!(ws.len(), 1);
        assert!(ws[0].message.contains("path-traversal"));
    }
}

// Sanitiser breadth — fixed-numeric-return subcommands strip taint so the
// result clears every sink. taint.rs covers `string length` / `llength`;
// this adds `string is`, `string match`, `string compare`, and confirms a
// non-numeric-return string op (`string toupper`) does NOT sanitise.
//
// tclsh: `string toupper "abc-def"` → `ABC-DEF` (a content string of the same
// shape — preserves a leading `-`, so it cannot be a taint sanitiser).
mod sanitiser_breadth {
    use super::super::*;

    #[test]
    fn string_is_integer_sanitises() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `string is integer …` returns a boolean (0/1) — a fixed numeric
        // return that cannot carry content taint.
        assert_eq!(
            channel_codes(
                "set x [read $fd]\nset ok [string is integer $x]\neval $ok",
                D,
            ),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn string_compare_sanitises() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `string compare a b` → an int in {-1,0,1}.
        assert_eq!(
            channel_codes(
                "set x [read $fd]\nset c [string compare $x foo]\nexpr $c",
                D,
            ),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn string_match_sanitises() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: `string match pat str` → boolean.
        assert_eq!(
            channel_codes("set x [read $fd]\nset m [string match a* $x]\nexpr $m", D,),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn string_toupper_does_not_sanitise() {
        crate::install_surfaces();
        // tclsh: `string toupper "abc-def"` → `ABC-DEF` (content string, same
        // shape) — NOT a fixed-numeric return, so taint flows through to eval.
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let ws = channel_of_code(
            "set x [read $fd]\nset u [string toupper $x]\neval $u",
            D,
            "T100",
        );
        assert!(ws.iter().any(|w| w.variable == "u"));
    }

    #[test]
    fn sanitiser_inside_command_sub_clears_argument() {
        crate::install_surfaces();
        // A sanitiser used as an embedded `[string length $x]` directly in a
        // sink's argument should clear the taint of that argument word — tclsh
        // proves `puts [string length $x]` outputs a NUMBER (`25` for a 25-char
        // value), never `$x`'s content, so there is no injectable output.
        //
        // The `expr` sink already gets this right (taint.rs proves
        // `expr {[string length $data]}` is silent), but the `puts`/`eval`/`exec`
        // sink loop (`emit_sink_warnings`) iterates the statement's SSA `uses`
        // directly and treats every `$var` syntactically present in the sink
        // argument as flowing in — even one consumed by an embedded sanitiser.
        //
        // `emit_sink_warnings` applies the embedded-sanitiser carve-out
        // (mirroring the expr/word_taint path), so a sanitiser-consumed `$x`
        // does not false-fire T101. Dialect build with a defined channel: tclsh
        // errors on an undefined `$fd`.
        assert!(
            !channel_of_code("set x [read $fd]\nputs [string length $x]", D, "T101")
                .iter()
                .any(|w| w.variable == "x")
        );
        // Control: a bare tainted value in the same sink still fires — the
        // carve-out is targeted (only vars fully consumed by a sanitiser), not
        // a blanket suppression.
        assert!(
            channel_of_code("set x [read $fd]\nputs $x", D, "T101")
                .iter()
                .any(|w| w.variable == "x")
        );
    }
}

// Dialect gating — every iRules sink code is silent under plain tcl8.6 even
// when the data is genuinely tainted, and every iRules SOURCE still taints
// under tcl8.6 (registered globally). Pins the source/sink dialect asymmetry
// that the whole-file premise relies on.
mod dialect_gating {
    use super::super::*;

    #[test]
    fn all_irule_sinks_silent_under_plain_tcl() {
        crate::install_surfaces();
        // Tainted data into HTTP::respond / HTTP::header / HTTP::redirect / log
        // under tcl8.6 → none of the IRULE codes fire.
        let src = "set d [read $fd]\nHTTP::respond 200 content $d\nHTTP::header insert X $d\nHTTP::redirect $d\nlog local0. $d";
        let cs = codes(src, D);
        assert!(!cs.iter().any(|c| c.starts_with("IRULE")));
    }

    #[test]
    fn an_irules_getter_is_no_command_under_plain_tcl() {
        crate::install_surfaces();
        // tclsh 8.6.18: `HTTP::uri` raises `invalid command name "HTTP::uri"`,
        // so the `eval` after it never runs and nothing is reported.
        assert!(!has("set u [HTTP::uri]\neval $u", D, "T100", "u"));
    }

    #[test]
    fn irules_sink_fires_under_irules_dialect() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // Control: the same HTTP::respond IS classified under f5-irules.
        assert_ne!(
            dialect_of_code(
                "set d [HTTP::payload]\nHTTP::respond 200 content $d",
                IR,
                "IRULE3001",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn generic_t100_t101_work_in_both_dialects() {
        crate::install_surfaces();
        // eval/puts sinks are dialect-agnostic.
        assert!(has("set x [HTTP::payload]\neval $x", IR, "T100", "x"));
        assert!(has("set x [HTTP::payload]\nputs $x", IR, "T101", "x"));
    }
}

// Interprocedural depth — colour-aware return summaries: a helper that
// passes through its argument carries the argument's taint AND colour to the
// caller; a helper that sanitises returns clean; a helper that introduces a
// source taints regardless of arguments. taint.rs covers the basic
// passthrough/sanitise/source cases; this pins colour transfer and the
// option-injection suppression surviving a passthrough.
mod interproc_depth {
    use super::super::*;

    #[test]
    fn passthrough_carries_taint_into_eval() {
        crate::install_surfaces();
        // A bare `return $x` passthrough carries the argument's TAINTED bit to the
        // caller, so the returned value is a T100 code-execution risk at `eval`.
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let src = "proc wrap {x} { return $x }\nset raw [read $fd]\nset w [wrap $raw]\neval $w";
        assert!(
            channel_of_code(src, D, "T100")
                .iter()
                .any(|w| w.variable == "w")
        );
    }

    #[test]
    fn passthrough_conservatively_loses_source_option_safety_colour() {
        crate::install_surfaces();
        // A direct copy preserves the source's PATH_PREFIXED (so `regexp $w` is
        // T102-clean — taint.rs `path_prefixed_copy_suppresses`), but the
        // interprocedural return summary for a bare `return $x` passthrough does
        // NOT carry the source-derived option-safety colour through the proc
        // boundary: the caller's `$w` is plain TAINTED, so T102 fires. This is
        // the conservative (over-warning, no-false-negative) direction and
        // matches taint.rs `helper_passthrough_generic_taint_fires_t102`;
        // it is pinned here for the *coloured*-source case (HTTP::uri, which is
        // T102-safe when copied directly but not when passed through `wrap`).
        let src =
            "proc wrap {x} { return $x }\nset uri [HTTP::uri]\nset w [wrap $uri]\nregexp $w test";
        assert_ne!(
            of_code(src, IR, "T102"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn sanitising_helper_result_via_var_clears_t101() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // tclsh: the helper returns `string length` (an int) → clean. Captured
        // into `$n` first (the canonical sanitiser-propagation form), `puts $n`
        // is T101-clean. (The embedded form `puts [len $raw]` hits the
        // emit_sink_warnings false positive documented in w313/sanitiser_breadth
        // — avoided here by binding the result to a variable.)
        let src = "proc len {x} { return [string length $x] }\nset raw [read $fd]\nset n [len $raw]\nputs $n";
        assert_eq!(
            channel_of_code(src, D, "T101"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        let control = "proc len {x} { return [string length $x] }\nset raw [read $fd]\nset n [len $raw]\nputs $raw";
        let warnings = channel_of_code(control, D, "T101");
        assert!(
            warnings
                .iter()
                .any(|warning| warning.variable == "raw" && warning.sink_command.contains("puts"))
        );
    }

    #[test]
    fn source_returning_helper_taints_t104() {
        crate::install_surfaces();
        // f5-dialect: a helper returning HTTP::header (generic taint) feeding a
        // socket address → T104 at the caller.
        let src = "proc host {} { return [HTTP::header Host] }\nset h [host]\nsocket $h 80";
        assert!(has(src, D, "T104", "h"));
    }

    #[test]
    fn tainted_arg_into_helper_with_internal_sink_warns() {
        crate::install_surfaces();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        // The sink lives inside the helper; the tainted actual flows in and trips
        // it (the entry-taint seeding path).
        let src = "proc run {cmd} { eval $cmd }\nset raw [read $fd]\nrun $raw";
        let ws = channel_of_code(src, D, "T100");
        assert!(ws.iter().any(|w| w.sink_command == "eval"));
    }
}
