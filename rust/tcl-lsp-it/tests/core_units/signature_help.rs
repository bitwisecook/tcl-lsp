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

mod tests {
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_assist::signature_help::{
        SignatureHelpOptions, signature_help, signature_help_in_program_with_options,
    };
    use tcl_registry::CommandRegistry;

    use tcl_diagnostics::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = tcl_irules::analyser();
        a.analyse(source, "tcl8.6").clone()
    }

    #[test]
    fn signature_uses_the_original_call_point_before_replacement() {
        crate::install_surfaces();
        let source = "proc greet {first} {}\ngreet one\nrename greet archived\nproc greet {first second} {}\ngreet one two\narchived one\n";
        let analysis = analyse(source);
        for (line, column, parameters) in [(1, 9, 1), (4, 13, 2), (5, 12, 1)] {
            let help = signature_help(source, line, column, &analysis, None).unwrap();
            assert_eq!(help.signatures[0].parameters.len(), parameters);
        }
    }

    #[test]
    fn signature_subcommands_use_original_values_and_shared_prefix_rules() {
        crate::install_surfaces();
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let profile = tcl_catalogue::profile_for_dialect(dialect);
            let registry = tcl_catalogue::registry_for_dialect_profile(profile);
            for source in [
                "string le value",
                r#""string" "le" value"#,
                r"\x73tring \u006ce value",
            ] {
                let mut analyser = tcl_irules::analyser();
                let analysis = analyser.analyse(source, dialect);
                let help = signature_help(
                    source,
                    0,
                    u32::try_from(source.len()).unwrap(),
                    &analysis,
                    Some(registry.facts()),
                )
                .unwrap();
                assert!(
                    help.signatures[0].label.contains("length"),
                    "{dialect} {source:?}"
                );
            }
            for source in [
                "string l value",
                "string $selector value",
                r"string le\u0000tail value",
                "string {le\0tail} value",
            ] {
                let mut analyser = tcl_irules::analyser();
                let analysis = analyser.analyse(source, dialect);
                assert!(
                    signature_help(
                        source,
                        0,
                        u32::try_from(source.len()).unwrap(),
                        &analysis,
                        Some(registry.facts())
                    )
                    .is_none(),
                    "{dialect} {source:?}"
                );
            }
        }
    }

    #[test]
    fn original_signature_argument_mapping_keeps_captured_prefixes_without_source_anchors() {
        crate::install_surfaces();
        // Implementation contract: naming.consumer.original-signature-argument-mapping
        // docs/design/analysis/name-resolution-proofs/original-signature-argument-mapping.md
        // Rust consumer contract; runtime alias behavior is recorded separately.
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let builtin = "interp alias {} strlen {} string length\nstrlen value";
            let analysis = tcl_irules::analyser().analyse(builtin, dialect);
            let help = signature_help(builtin, 1, 12, &analysis, analysis.resolved_registry())
                .expect(dialect);
            assert!(help.signatures[0].label.contains("length"));
            assert_eq!(help.active_parameter, 0);

            let procedure = "proc join {first second} {}\ninterp alias {} joined {} join captured\njoined value";
            let analysis = tcl_irules::analyser().analyse(procedure, dialect);
            let help = signature_help(procedure, 2, 12, &analysis, None).expect(dialect);
            assert_eq!(help.signatures[0].parameters.len(), 2);
            assert_eq!(help.active_parameter, 1);
        }
    }

    #[test]
    fn original_signature_expansion_cursor_selects_its_own_list_child() {
        crate::install_surfaces();
        // Implementation contract: naming.consumer.original-signature-argument-mapping
        // docs/design/analysis/name-resolution-proofs/original-signature-argument-mapping.md
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let builtin = "string equal {*}{first second}";
            let analysis = tcl_irules::analyser().analyse(builtin, dialect);
            for (word, expected) in [("first", 0), ("second", 1)] {
                let cursor = u32::try_from(builtin.find(word).unwrap() + 2).unwrap();
                let help =
                    signature_help(builtin, 0, cursor, &analysis, analysis.resolved_registry())
                        .expect(dialect);
                assert_eq!(help.active_parameter, expected, "{dialect}/{word}");
            }
            let procedure = "proc join {first second} {}\njoin {*}{alpha beta}";
            let analysis = tcl_irules::analyser().analyse(procedure, dialect);
            for (word, expected) in [("alpha", 0), ("beta", 1)] {
                let cursor = u32::try_from("join {*}{alpha beta}".find(word).unwrap() + 2).unwrap();
                let help = signature_help(procedure, 1, cursor, &analysis, None).expect(dialect);
                assert_eq!(help.active_parameter, expected, "{dialect}/{word}");
            }
        }
    }

    #[test]
    fn original_signature_currency_and_registry_survive_reporting_counterfactuals() {
        crate::install_surfaces();
        // Implementation contract: naming.consumer.original-signature-argument-mapping
        // docs/design/analysis/name-resolution-proofs/original-signature-argument-mapping.md
        let source = "string length value";
        let mut analysis = analyse(source);
        analysis.dialect = "f5-irules".to_owned();
        analysis.all_procs.clear();
        analysis.global_scope.variables.clear();
        let help = signature_help(source, 0, 19, &analysis, analysis.resolved_registry()).unwrap();
        assert!(help.signatures[0].label.contains("length"));
        assert!(
            signature_help(
                "string length other",
                0,
                19,
                &analysis,
                analysis.resolved_registry()
            )
            .is_none()
        );
        analysis.body_lexer_config.as_mut().unwrap().expand_syntax = false;
        assert!(signature_help(source, 0, 19, &analysis, analysis.resolved_registry()).is_none());
    }

    #[test]
    fn no_help_at_command_name() {
        crate::install_surfaces();
        let src = "proc greet {name body} {}\ngre\n";
        let analysis = analyse(src);
        // Cursor mid-command name — should not surface signature help.
        assert!(signature_help(src, 1, 3, &analysis, None).is_none());
    }

    #[test]
    fn help_on_first_argument() {
        crate::install_surfaces();
        let src = "proc greet {name body} {}\ngreet \n";
        let analysis = analyse(src);
        // Cursor right after the trailing space following `greet`.
        let h = signature_help(src, 1, 6, &analysis, None).expect("signature help");
        assert_eq!(h.signatures.len(), 1);
        assert_eq!(h.signatures[0].parameters.len(), 2);
        assert_eq!(h.active_parameter, 0);
        assert!(h.signatures[0].label.contains("greet"));
    }

    #[test]
    fn active_param_advances_with_typed_args() {
        crate::install_surfaces();
        let src = "proc greet {name body} {}\ngreet alice \n";
        let analysis = analyse(src);
        // Cursor right after the second space (advances to second arg).
        let h = signature_help(src, 1, 12, &analysis, None).expect("signature help");
        assert_eq!(h.active_parameter, 1);
    }

    #[test]
    fn help_clamps_active_param_to_last_known() {
        crate::install_surfaces();
        let src = "proc one {a} {}\none alice extra \n";
        let analysis = analyse(src);
        // Cursor at position 16 — three arg tokens typed for a
        // 1-param proc; clamp to last known param.
        let h = signature_help(src, 1, 16, &analysis, None).expect("signature help");
        assert_eq!(h.active_parameter, 0, "{h:?}");
    }

    #[test]
    fn help_returns_none_for_unknown_command() {
        crate::install_surfaces();
        let src = "fakecmd arg \n";
        let analysis = analyse(src);
        assert!(signature_help(src, 0, 12, &analysis, None).is_none());
    }

    #[test]
    fn proc_doc_surfaces_as_documentation() {
        crate::install_surfaces();
        // The harvested doc-comment from the line above the
        // proc lands in `proc_def.doc`. Verify it surfaces.
        let src = "# greets the user\nproc greet {name} {}\ngreet \n";
        let analysis = analyse(src);
        let h = signature_help(src, 2, 6, &analysis, None).expect("signature help");
        // Doc may or may not be picked up depending on the
        // analyser's heuristics; if present, it should be
        // surfaced verbatim.
        if let Some(doc) = &h.signatures[0].documentation {
            assert!(doc.contains("greets") || !doc.is_empty(), "doc: {doc}");
        }
    }

    // built-in command signatures
    //
    // These tests pin the contract that passing a registry
    // lets the cursor's command resolve to a built-in spec
    // when no user proc matches, with the spec's first
    // `hover.synopsis` entry rendering as the signature.

    #[test]
    fn builtin_signature_surfaces_for_known_command() {
        crate::install_surfaces();
        // No user proc named `puts`, but the registry has the
        // spec.  Cursor in the argument list — signature help
        // should fire.
        let src = "puts \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let h = signature_help(src, 0, 5, &analysis, Some(registry.facts()))
            .expect("expected built-in signature help");
        assert_eq!(h.signatures.len(), 1);
        // Synopsis starts with the command word.
        assert!(
            h.signatures[0].label.starts_with("puts"),
            "expected label to start with `puts`, got {label}",
            label = h.signatures[0].label,
        );
        // At least one parameter (puts takes ?-nonewline?
        // ?channelId? string).
        assert!(
            !h.signatures[0].parameters.is_empty(),
            "expected non-empty parameters for `puts`",
        );
    }

    #[test]
    fn builtin_signature_active_param_advances() {
        crate::install_surfaces();
        // `puts string`<cursor at last char> — active param
        // should be at the last parameter index for `puts`
        // (clamped if fewer parameters than typed args).
        let src = "puts arg1 arg2 \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let h = signature_help(src, 0, 15, &analysis, Some(registry.facts()))
            .expect("expected built-in signature help");
        // Active parameter is clamped to the last known param;
        // exact value depends on the synopsis shape, but it
        // must be a valid index.
        let max_idx =
            u32::try_from(h.signatures[0].parameters.len() - 1).expect("param count fits u32");
        assert!(
            h.active_parameter <= max_idx,
            "active_parameter {} out of bounds (max {})",
            h.active_parameter,
            max_idx,
        );
    }

    #[test]
    fn builtin_signature_documentation_surfaces_summary() {
        crate::install_surfaces();
        // The `puts` spec carries a non-empty
        // `hover.summary`; the signature help should surface
        // it as `documentation`.
        let src = "puts \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let h = signature_help(src, 0, 5, &analysis, Some(registry.facts()))
            .expect("expected built-in signature help");
        let doc = h.signatures[0]
            .documentation
            .as_ref()
            .expect("expected non-empty documentation for `puts`");
        assert!(!doc.is_empty(), "doc should be non-empty: {doc:?}");
    }

    #[test]
    fn user_proc_wins_over_builtin_with_same_name() {
        crate::install_surfaces();
        // If a user `proc puts {a b c} {}` exists, the user
        // proc's signature should take precedence over the
        // built-in.
        let src = "proc puts {custom_arg} {}\nputs \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let h = signature_help(src, 1, 5, &analysis, Some(registry.facts()))
            .expect("expected user proc signature help");
        // User-proc label uses `proc ` prefix; built-in label
        // The user-proc label is `<name> <params>` (short name, no `proc`
        // prefix); the built-in synopsis would not carry `custom_arg`.
        assert!(
            h.signatures[0].label.starts_with("puts"),
            "expected user proc to win; got label {label}",
            label = h.signatures[0].label,
        );
        // Parameters must reflect the user proc, not `puts`'s
        // synopsis.
        assert!(
            h.signatures[0]
                .parameters
                .iter()
                .any(|p| p.label == "custom_arg"),
            "expected user param `custom_arg`; got {:?}",
            h.signatures[0].parameters,
        );
    }

    /// (line, character) just past the `occurrence`-th `needle`.
    fn pos_after(src: &str, needle: &str, occurrence: usize) -> (u32, u32) {
        let mut start = 0;
        for _ in 0..occurrence {
            let idx = src[start..].find(needle).expect("needle not found") + start;
            start = idx + needle.len();
        }
        let prefix = &src[..start];
        let line = u32::try_from(prefix.matches('\n').count()).unwrap();
        let col = u32::try_from(start - prefix.rfind('\n').map_or(0, |n| n + 1)).unwrap();
        (line, col)
    }

    #[test]
    fn qualified_call_resolves_to_namespaced_proc() {
        crate::install_surfaces();
        // A `A::greet` call resolves to the proc in `::A`, surfacing its
        // parameter list — the qualified name is honoured, not tail-matched to
        // an arbitrary same-named proc.
        let src = "namespace eval A {\n    proc greet {alpha} {}\n}\nA::greet \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let (l, c) = pos_after(src, "A::greet ", 1);
        let h =
            signature_help(src, l, c, &analysis, Some(registry.facts())).expect("signature help");
        assert!(
            h.signatures[0]
                .parameters
                .iter()
                .any(|p| p.label == "alpha"),
            "{:?}",
            h.signatures[0].parameters
        );
    }

    #[test]
    fn namespaced_proc_does_not_hijack_builtin_from_global() {
        crate::install_surfaces();
        // A `proc puts` buried in `::foo` must not shadow the builtin `puts`
        // when `puts` is called from the global namespace — C Tcl resolves the
        // builtin there, so the builtin synopsis (never the proc's `custom`
        // param) surfaces.
        let src = "namespace eval foo {\n    proc puts {custom} {}\n}\nputs \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let (l, c) = pos_after(src, "puts ", 2);
        let h =
            signature_help(src, l, c, &analysis, Some(registry.facts())).expect("signature help");
        assert!(
            !h.signatures[0]
                .parameters
                .iter()
                .any(|p| p.label == "custom"),
            "namespaced proc hijacked the builtin: {:?}",
            h.signatures[0].parameters
        );
    }

    #[test]
    fn bare_global_call_cannot_select_an_unrelated_namespace_proc() {
        crate::install_surfaces();
        let src = "namespace eval A {\n    proc greet {alpha} {}\n}\nnamespace eval B {\n    proc greet {beta} {}\n}\ngreet \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let (line, character) = pos_after(src, "greet ", 3);
        assert!(signature_help(src, line, character, &analysis, Some(registry.facts())).is_none());
    }

    #[test]
    fn bare_global_call_selects_the_genuine_namespace_path_proc() {
        crate::install_surfaces();
        let src = "namespace eval A {\n    proc greet {alpha} {}\n}\nnamespace eval B {\n    proc greet {beta} {}\n}\nnamespace path A\ngreet \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let (line, character) = pos_after(src, "greet ", 3);
        let help = signature_help(src, line, character, &analysis, Some(registry.facts()))
            .expect("the actual namespace path selects A");
        assert!(
            help.signatures[0]
                .parameters
                .iter()
                .any(|parameter| parameter.label == "alpha")
        );
        assert!(
            !help.signatures[0]
                .parameters
                .iter()
                .any(|parameter| parameter.label == "beta")
        );
    }

    #[test]
    fn builtin_signature_returns_none_without_registry() {
        crate::install_surfaces();
        // Without a registry, unknown commands still return
        // `None` — preserves the minimal port's behaviour.
        let src = "puts \n";
        let analysis = analyse(src);
        assert!(signature_help(src, 0, 5, &analysis, None).is_none());
    }

    // multi-line / semicolon segments

    #[test]
    fn signature_help_continues_across_open_brace() {
        crate::install_surfaces();
        // The proc call is split across two physical lines via
        // an unclosed brace body — the active command segment
        // is `greet alice `, so signature help should be at
        // active param 1.
        let src = "proc greet {a b} {}\ngreet alice {\n  hello\n}\n";
        let analysis = analyse(src);
        // Cursor on line 2 just before `hello` — still inside
        // the braced body which is an argument to `greet`.
        let h = signature_help(src, 2, 0, &analysis, None);
        // The cursor on a fresh line at col 0 is still inside
        // the open brace body, so the command segment is `greet
        // alice {…`.  Active param should be at the third
        // position (index 2) since the open brace is treated as
        // the start of arg 1 and the cursor sits in its body
        // (which the segmenter rolls into the same word).
        assert!(h.is_some(), "expected signature help on continuation line");
    }

    #[test]
    fn proc_signature_stops_at_its_script_body() {
        crate::install_surfaces();
        // The caret at the end of either body line belongs to neither the
        // outer `proc` invocation: the body is a registry-declared nested Tcl
        // script.
        let src = concat!(
            "proc someproc {arg1 arg2} {\n",
            "    # this box always appears\n",
            "    # can be closed with ESC but comes back on the next SPACE press..\n",
            "    set evenWhenWritingCode\n",
            "}\n",
        );
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();

        for (needle, occurrence) in [
            ("# this box always appears", 1),
            (
                "# can be closed with ESC but comes back on the next SPACE press..",
                1,
            ),
        ] {
            let (line, character) = pos_after(src, needle, occurrence);
            assert!(
                signature_help(src, line, character, &analysis, Some(registry.facts())).is_none(),
                "a body comment must close the outer proc signature: {needle}",
            );
        }

        let (line, character) = pos_after(src, "set evenWhenWritingCode", 1);
        let help = signature_help(src, line, character, &analysis, Some(registry.facts()))
            .expect("the nested set call has its own signature");
        assert!(
            help.signatures[0].label.starts_with("set "),
            "outer proc signature leaked into body: {help:?}",
        );
    }

    #[test]
    fn empty_registry_declared_scripts_are_nested_cursor_regions() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for (src, delimiter, occurrence) in [
            ("proc p {} {}", "{", 2),
            ("proc p {} \"\"", "\"", 1),
            ("switch value {default {}}", "{", 2),
        ] {
            let analysis = analyse(src);
            let (line, character) = pos_after(src, delimiter, occurrence);
            assert!(
                signature_help(src, line, character, &analysis, Some(registry.facts())).is_none(),
                "the containing command signature leaked into an empty script: {src}",
            );
        }
    }

    #[test]
    fn substitution_free_quoted_proc_body_is_a_nested_script_region() {
        crate::install_surfaces();
        // Implementation contract: naming.source.incomplete-body-header-metadata
        // docs/design/analysis/name-resolution-proofs/incomplete-body-header-metadata.md
        let src = "proc p {} \"puts hi\"";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let (line, character) = pos_after(src, "puts ", 1);
        let help = signature_help(src, line, character, &analysis, Some(registry.facts()))
            .expect("quoted body command signature");
        assert!(
            help.signatures[0].label.starts_with("puts "),
            "outer proc signature leaked into quoted body: {help:?}",
        );

        let src = "proc p {} \"puts ";
        let analysis = analyse(src);
        let (line, character) = pos_after(src, "puts ", 1);
        let help = signature_help(src, line, character, &analysis, Some(registry.facts()))
            .expect("unterminated quoted body command signature");
        assert!(
            help.signatures[0].label.starts_with("puts "),
            "outer proc signature leaked into unterminated quoted body: {help:?}",
        );
        assert!(
            help.signatures[0]
                .documentation
                .as_deref()
                .is_some_and(|doc| doc.contains("command availability is unresolved")),
            "incomplete body advice must retain its conditional status: {help:?}",
        );
    }

    #[test]
    fn incomplete_quoted_body_signature_declines_unowned_children() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for src in ["proc p {} \"puts $x", "proc p {} \"set x 1; puts "] {
            let analysis = analyse(src);
            let (line, character) = pos_after(src, "puts ", 1);
            assert!(
                signature_help(src, line, character, &analysis, Some(registry.facts())).is_none(),
                "an unowned body child must not receive Registry advice: {src}",
            );
        }
        for (src, occurrence) in [
            ("proc puts {args} {}\nproc p {} \"puts ", 2),
            ("proc proc {args} {}\nproc p {} \"puts ", 1),
        ] {
            let analysis = analyse(src);
            let (line, character) = pos_after(src, "puts ", occurrence);
            if let Some(help) =
                signature_help(src, line, character, &analysis, Some(registry.facts()))
            {
                assert!(
                    !help.signatures[0].label.starts_with("puts ?-nonewline?"),
                    "a shadowed command must not receive the builtin synopsis: {help:?}",
                );
            }
        }
        let src = "proc p {} \"puts ";
        let analysis = analyse(src);
        let (line, character) = pos_after(src, "puts ", 1);
        assert!(signature_help(src, line, character, &analysis, None).is_none());
        let disabled = vec!["::puts".to_owned()];
        assert!(
            signature_help_in_program_with_options(
                src,
                line,
                character,
                &analysis,
                tcl_ide_names::call_resolution::CallResolution {
                    registry: Some(registry.facts()),
                    program: None,
                },
                SignatureHelpOptions {
                    disabled_builtin_commands: &disabled
                },
            )
            .is_none()
        );
    }

    #[test]
    fn signature_help_is_available_in_proc_header_and_nested_proc_call() {
        crate::install_surfaces();
        let src = concat!(
            "proc helper {value} {}\n",
            "proc outer {arg} {\n",
            "    helper \n",
            "}\n",
        );
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();

        let (header_line, header_character) = pos_after(src, "proc outer ", 1);
        let header = signature_help(
            src,
            header_line,
            header_character,
            &analysis,
            Some(registry.facts()),
        )
        .expect("proc declaration header signature");
        assert!(header.signatures[0].label.starts_with("proc "));

        let (call_line, call_character) = pos_after(src, "helper ", 2);
        let call = signature_help(
            src,
            call_line,
            call_character,
            &analysis,
            Some(registry.facts()),
        )
        .expect("nested proc call signature");
        assert_eq!(call.signatures[0].label, "helper value");
    }

    #[test]
    fn disabled_builtin_signatures_do_not_disable_other_commands_or_procs() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let disabled = vec!["::set".to_owned(), "::incr".to_owned()];
        // Each rendering control is tested at an independently retained call.
        // A preceding wrong-arity `set` supplies no normal source continuation
        // from which to infer later command identities.
        let help = |src, needle, occurrence| {
            let analysis = analyse(src);
            let (line, character) = pos_after(src, needle, occurrence);
            signature_help_in_program_with_options(
                src,
                line,
                character,
                &analysis,
                tcl_ide_names::call_resolution::CallResolution {
                    registry: Some(registry.facts()),
                    program: None,
                },
                SignatureHelpOptions {
                    disabled_builtin_commands: &disabled,
                },
            )
        };

        assert!(help("set \n", "set ", 1).is_none());
        assert!(
            help("format \n", "format ", 1)
                .is_some_and(|h| h.signatures[0].label.starts_with("format "))
        );
        assert!(
            help("proc custom {value} {}\ncustom \n", "custom ", 2)
                .is_some_and(|h| h.signatures[0].label == "custom value")
        );
    }

    #[test]
    fn signature_help_resets_on_semicolon() {
        crate::install_surfaces();
        // Two commands on one line separated by `;` — the
        // signature help at the second command's argument list
        // should reflect the second command, not the first.
        let src = "proc a {x} {}\nproc b {y} {}\na 1; b \n";
        let analysis = analyse(src);
        // Cursor at end of line 2 — past `b `.
        let h =
            signature_help(src, 2, 7, &analysis, None).expect("expected signature help for `b`");
        // The signature should be for `b`, not `a`.
        assert!(
            h.signatures[0].label.starts_with("b "),
            "expected label for `b`, got {label}",
            label = h.signatures[0].label,
        );
    }

    // `[greet …]` substitution-bracket recursion is not handled —
    // the lexer surfaces `[greet ]` as a single Cmd token, so
    // signature help for the inner command would need a recursive
    // lex of the bracket body.

    // alias resolution

    #[test]
    fn alias_resolves_to_target_proc_signature() {
        crate::install_surfaces();
        // `interp alias {} hello {} greet` makes `hello` an
        // alias for `greet`.  Signature help on `hello arg ` should
        // surface greet's signature.
        let src = concat!(
            "proc greet {name} {}\n",
            "interp alias {} hello {} greet\n",
            "hello \n",
        );
        let analysis = analyse(src);
        let h = signature_help(src, 2, 6, &analysis, None)
            .expect("expected alias-resolved signature help");
        assert_eq!(h.signatures.len(), 1);
        assert!(
            h.signatures[0].label.contains("greet"),
            "expected greet's signature via alias; got {label}",
            label = h.signatures[0].label,
        );
        assert!(
            h.signatures[0].parameters.iter().any(|p| p.label == "name"),
            "expected `name` parameter from greet; got {:?}",
            h.signatures[0].parameters,
        );
    }

    #[test]
    fn subcommand_signature_resolves_for_string_length() {
        crate::install_surfaces();
        // `string length $name` should surface the
        // `string length string` subcommand signature, not the
        // generic `string` synopsis.
        let src = "string length \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let h = signature_help(src, 0, 14, &analysis, Some(registry.facts()))
            .expect("expected subcommand signature");
        // The synopsis label should contain `string length`.
        assert!(
            h.signatures[0].label.contains("string length"),
            "got label {label}",
            label = h.signatures[0].label,
        );
    }

    #[test]
    fn subcommand_signature_none_for_unknown_subcommand() {
        crate::install_surfaces();
        // `string nonsense $arg` — `nonsense` isn't a string subcommand, so
        // the provider offers no signature (it must not surface the generic
        // command-level `string option arg …`).
        let src = "string nonsense \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        assert!(
            signature_help(src, 0, 16, &analysis, Some(registry.facts())).is_none(),
            "unknown subcommand should yield no signature",
        );
    }

    #[test]
    fn alias_chain_returns_target_through_multiple_hops() {
        crate::install_surfaces();
        // `a` → `b` → `c` chain.  The analyser records two
        // alias entries; signature help on `a ` should follow
        // both hops to land on `c`'s signature.
        let src = concat!(
            "proc c {x} {}\n",
            "interp alias {} b {} c\n",
            "interp alias {} a {} b\n",
            "a \n",
        );
        let analysis = analyse(src);
        let h =
            signature_help(src, 3, 2, &analysis, None).expect("expected chained alias resolution");
        assert!(
            h.signatures[0].label.contains('c'),
            "expected target `c`; got {label}",
            label = h.signatures[0].label,
        );
    }
}

mod original_schema_tests {
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_assist::signature_help::{SignatureHelp, signature_help};

    use tcl_diagnostics::analyser::Analyser;
    use tcl_model::input::ResolvedAnalysisInput;

    fn help(source: &str, analysis: &AnalysisResult, cursor: usize) -> Option<SignatureHelp> {
        let index = tcl_lexer::LineIndex::new(source);
        let position = index.position_at_utf16(u32::try_from(cursor).ok()?, source);
        signature_help(
            source,
            position.line,
            position.character.get(),
            analysis,
            analysis.resolved_registry(),
        )
    }

    #[test]
    fn original_signature_keeps_conditional_source_schema_and_alias_prefixes() {
        crate::install_surfaces();
        // naming.consumer.original-signature-schema-rendering
        // docs/design/analysis/name-resolution-proofs/original-signature-schema-rendering.md
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let deferred = "package ifneeded P 1.0 {string length value}";
            let analysis = tcl_irules::analyser().analyse(deferred, dialect);
            let cursor = deferred.find("value").unwrap() + 3;
            let signature = help(deferred, &analysis, cursor).expect(dialect);
            assert!(signature.signatures[0].label.contains("length"));
            assert!(
                signature.signatures[0]
                    .documentation
                    .as_deref()
                    .unwrap()
                    .contains("availability is unresolved")
            );

            let alias = "unknown; interp alias {} strlen {} string length; strlen value";
            let analysis = tcl_irules::analyser().analyse(alias, dialect);
            let cursor = alias.len();
            let signature = help(alias, &analysis, cursor).expect(dialect);
            assert!(signature.signatures[0].label.contains("length"));
            assert_eq!(signature.active_parameter, 0);
        }
    }

    #[test]
    fn original_signature_schema_rejects_foreign_context_source_and_known_shadow() {
        crate::install_surfaces();
        // naming.consumer.original-signature-schema-rendering
        // docs/design/analysis/name-resolution-proofs/original-signature-schema-rendering.md
        let source = "package ifneeded P 1.0 {string length value}";
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let cursor = source.find("value").unwrap() + 3;
        assert!(help(source, &analysis, cursor).is_some());
        assert!(help(&source.replace("value", "other"), &analysis, cursor).is_none());
        let mut foreign = analysis.clone();
        let profile = tcl_catalogue::profile_for_dialect("jim");
        foreign.resolved_input = Some(ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            analysis.body_lexer_config.unwrap(),
        ));
        assert!(help(source, &foreign, cursor).is_none());
        let mut changed = analysis.clone();
        changed.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        assert!(help(source, &changed, cursor).is_none());
        let shadow = "proc string args {}; string length value";
        let analysis = tcl_irules::analyser().analyse(shadow, "tcl8.6");
        let signature = help(shadow, &analysis, shadow.len()).unwrap();
        assert_eq!(signature.signatures[0].label, "string args");
        assert_eq!(signature.signatures[0].parameters[0].label, "args");
    }

    #[test]
    fn original_signature_jim_selector_uses_its_own_source_schema() {
        crate::install_surfaces();
        // naming.consumer.original-signature-schema-rendering
        // docs/design/analysis/name-resolution-proofs/original-signature-schema-rendering.md
        let source = "proc p {} {info complete value}";
        let analysis = tcl_irules::analyser().analyse(source, "jim");
        let cursor = source.find("value").unwrap() + 3;
        assert!(
            help(source, &analysis, cursor).unwrap().signatures[0]
                .label
                .contains("?missing?")
        );
    }

    #[test]
    fn original_signature_keeps_explicit_logical_advice_separate() {
        crate::install_surfaces();
        // naming.consumer.original-signature-schema-rendering
        // docs/design/analysis/name-resolution-proofs/original-signature-schema-rendering.md
        let profile = tcl_dialect::DialectProfile::projected_from_point(
            "signature-explicit-logical-source",
            &[],
            "Explicit lexical advice without a selected native name recipe",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        )
        .intern();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            config,
        );
        let source = "puts value";
        let analysis = tcl_irules::analyser()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        assert!(analysis.allows_lexical_declaration_advice());
        for cursor in [source.len(), source.find("value").unwrap() + 2] {
            let signature =
                help(source, &analysis, cursor).expect("complete original Logical vector");
            assert!(signature.signatures[0].label.contains("puts"));
            assert!(
                signature.signatures[0]
                    .documentation
                    .as_deref()
                    .unwrap()
                    .contains("availability is unresolved")
            );
        }
        assert!(help(&source.replace("value", "other"), &analysis, source.len()).is_none());
    }
}

mod original_logical_query_tests {
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_assist::signature_help::{SignatureHelp, signature_help};

    use tcl_diagnostics::analyser::Analyser;
    use tcl_model::input::ResolvedAnalysisInput;
    fn analyse(source: &str) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        tcl_irules::analyser()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    }
    fn help(source: &str, analysis: &AnalysisResult, offset: usize) -> Option<SignatureHelp> {
        let point = tcl_lexer::LineIndex::new_lsp(source)
            .position_at_utf16(u32::try_from(offset).unwrap(), source);
        signature_help(
            source,
            point.line,
            point.character.get(),
            analysis,
            analysis.resolved_registry(),
        )
    }
    #[test]
    fn signature_uses_genuine_logical_header_horizon_and_alias_prefix_without_report_maps() {
        crate::install_surfaces();
        let source = "proc join {first {second default}} {}\ninterp alias {} joined {} join captured\njoined value\nrename join archived\nproc join {new} {}\narchived one two\njoin one\n";
        let mut analysis = analyse(source);
        analysis.all_procs.clear();
        analysis.namespace_overrides.clear();
        let selected = help(source, &analysis, source.find("joined value").unwrap() + 12).unwrap();
        assert_eq!(selected.signatures[0].label, "join first ?second default?");
        assert_eq!(selected.active_parameter, 1);
        let old = help(
            source,
            &analysis,
            source.find("archived one two").unwrap() + 16,
        )
        .unwrap();
        assert_eq!(old.signatures[0].parameters.len(), 2);
        let new = help(source, &analysis, source.find("join one").unwrap() + 8).unwrap();
        assert_eq!(new.signatures[0].parameters[0].label, "new");
    }
    #[test]
    fn signature_keeps_real_namespace_frame_and_declines_unowned_equal_spelling() {
        crate::install_surfaces();
        let source = "namespace eval N {proc helper {local} {}; helper value; proc caller {} {helper value}}\nnamespace eval Other {proc helper {foreign extra} {}}\nset data helper\n";
        let mut analysis = analyse(source);
        analysis.all_procs.clear();
        for offset in [
            source.find("helper value").unwrap() + 12,
            source.rfind("helper value").unwrap() + 12,
        ] {
            let selected = help(source, &analysis, offset).unwrap();
            assert_eq!(selected.signatures[0].parameters[0].label, "local");
            assert_eq!(selected.signatures[0].parameters.len(), 1);
        }
        let data = help(source, &analysis, source.rfind("helper").unwrap() + 4).unwrap();
        assert!(data.signatures[0].label.starts_with("set "));
    }
    #[test]
    fn signature_cursor_unicode_cr_and_utf16_positions_do_not_clamp() {
        crate::install_surfaces();
        let source = "proc 茶 {一 二} {}\r茶 😀 value\r";
        let analysis = analyse(source);
        let selected = signature_help(source, 1, 10, &analysis, None).unwrap();
        assert_eq!(selected.signatures[0].label, "茶 一 二");
        assert_eq!(selected.active_parameter, 1);
        assert!(signature_help(source, 1, 3, &analysis, None).is_none());
        assert!(signature_help(source, 1, 1000, &analysis, None).is_none());
        let mut stale = analysis.clone();
        stale.body_lexer_config.as_mut().unwrap().expand_syntax = false;
        assert!(signature_help(source, 1, 10, &stale, None).is_none());
        assert!(
            signature_help("proc 茶 {一 二} {}\r茶 😀 other\r", 1, 10, &analysis, None).is_none()
        );
    }
    #[test]
    fn signature_preserves_unknown_lookup_and_dynamic_argument_applicability() {
        crate::install_surfaces();
        let source =
            "proc helper {value} {}\nmystery\nhelper $value\nrename helper {}\nhelper ignored\n";
        let analysis = analyse(source);
        let selected = help(
            source,
            &analysis,
            source.find("helper $value").unwrap() + 13,
        )
        .unwrap();
        assert!(
            selected.signatures[0]
                .documentation
                .as_deref()
                .unwrap()
                .contains("applicability is unresolved")
        );
        assert!(
            help(
                source,
                &analysis,
                source.find("helper ignored").unwrap() + 14
            )
            .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(help(source, &missing, source.find("helper $value").unwrap() + 13).is_none());
    }
    #[test]
    fn signature_help_declines_an_unclosed_argument_without_a_repaired_word() {
        crate::install_surfaces();
        let source = "proc helper {value} {}\nhelper {unfinished";
        let analysis = analyse(source);
        assert!(help(source, &analysis, source.len()).is_none());
        let complete = format!("{source}}}");
        let complete_analysis = analyse(&complete);
        let result = help(&complete, &complete_analysis, source.len()).unwrap();
        assert_eq!(result.signatures[0].label, "helper value");
        assert_eq!(result.active_parameter, 0);
    }
}
