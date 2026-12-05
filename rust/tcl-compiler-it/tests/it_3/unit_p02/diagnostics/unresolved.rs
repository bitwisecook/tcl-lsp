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

//! Moved from `tcl-compiler/src/analyser/diagnostics/unresolved.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

mod require_ordering_tests {
    use tcl_diagnostics::analyser::state::Analyser;

    /// `(code, message)` for the two package-requirement codes only — H301
    /// and the W120 it must stay disjoint from.
    fn diags(source: &str) -> Vec<(String, String)> {
        Analyser::new()
            .analyse(source, "tcl8.6")
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "H301" | "W120"))
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    fn count(source: &str, code: &str) -> usize {
        diags(source).iter().filter(|(c, _)| c == code).count()
    }

    fn slot_diags(source: &str) -> Vec<(String, String)> {
        Analyser::new()
            .analyse(source, "tcl8.6")
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code.as_str() == "W123")
            .map(|diagnostic| (diagnostic.code.to_string(), diagnostic.message.clone()))
            .collect()
    }

    fn slot_count(source: &str, code: &str) -> usize {
        slot_diags(source)
            .iter()
            .filter(|(candidate, _)| candidate == code)
            .count()
    }

    #[test]
    fn unresolved_slot_advice_uses_current_namespace_and_exported_import() {
        crate::install_surfaces();
        assert_eq!(
            slot_count(
                "namespace eval unrelated {proc helper {} {return wrong}}; helper",
                "W123"
            ),
            1
        );
        assert_eq!(
            slot_count(
                "namespace eval n {proc helper {} {return right}; namespace export helper}; namespace import ::n::*; helper",
                "W123"
            ),
            0
        );
        assert_eq!(
            slot_count(
                "namespace eval n {proc helper {} {return wrong}}; namespace import ::n::*; helper",
                "W123"
            ),
            1
        );
        assert_eq!(
            slot_count(
                "namespace eval n {proc helper {} {return right}}; namespace eval call {namespace path ::n; helper}",
                "W123"
            ),
            0
        );
    }

    /// `namespace import` calls the release's `auto_import` with each
    /// pattern. The stock one loads a definition only for a name the autoload
    /// index lists, so with no index entry the import links exactly what the
    /// namespace exports.
    ///
    /// A quoted word with no substitution is one pushed literal, and a word
    /// of several parts is a fresh string; neither can carry an abstract
    /// list representation whose length callback might run anything.
    ///
    /// tclsh 8.6.18, 9.0.4 and 9.1.0: `tcl::unsupported::disassemble script
    /// {llength "a b"; llength {a b}}` pushes the same literal index for
    /// both, and `tcl::unsupported::representation "a b $n"` reports a
    /// string object with a refcount of 1.
    #[test]
    fn a_quoted_or_compound_list_operand_keeps_the_command_world() {
        crate::install_surfaces();
        for release in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            for operand in ["\"a b\"", "\"a\\tb $n\"", "{a b}"] {
                let source = format!("set n 1\nset m [llength {operand}]\nnosuch\n");
                let result = tcl_diagnostics::analyser::Analyser::new().analyse(&source, release);
                assert_eq!(
                    result
                        .diagnostics
                        .iter()
                        .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
                        .count(),
                    1,
                    "{release}: {operand}"
                );
            }
        }
    }

    /// Absence advice survives a channel read stored and incremented, and a
    /// clock reading compiled inside a procedure body.
    ///
    /// tclsh 8.6.18, 9.0.4 and 9.1.0: `tcl::unsupported::representation
    /// [gets $f]` and `[read $f]` report a string object with a refcount of
    /// 1, and `[gets $f line]` an int. tclsh 8.6.18 and 9.0.4 disassemble
    /// `clock seconds` to `clockRead 3` and `clock clicks -mil` to
    /// `clockRead 2`; the member word is not an operand of the instruction.
    #[test]
    fn a_channel_read_or_compiled_clock_reading_keeps_the_command_world() {
        crate::install_surfaces();
        for release in ["tcl8.6", "tcl9.0"] {
            for source in [
                "set x [gets stdin]\nincr x\nnosuch\n",
                "set y [read stdin]\nappend y z\nnosuch\n",
                "proc p {} {clock seconds; nosuch}\np\n",
                "proc p {} {clock clicks -mil; nosuch}\np\n",
            ] {
                let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, release);
                assert_eq!(
                    result
                        .diagnostics
                        .iter()
                        .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
                        .count(),
                    1,
                    "{release}: {source}"
                );
            }
        }
    }

    /// `eval` and `uplevel` given one braced literal script do what that
    /// script does, in the frame the level names; a computed script may do
    /// anything.
    ///
    /// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 all print
    /// `::N/::/::T/8/7 hello` for:
    ///
    /// ```tcl
    /// namespace eval ::T {
    ///     proc who {} { return [uplevel 1 {namespace current}] }
    ///     proc top {} { return [uplevel #0 {namespace current}] }
    ///     proc here {} { return [eval {namespace current}] }
    ///     proc setit {} { uplevel 1 {set v 7}; eval {set w 8}; return $w }
    /// }
    /// namespace eval ::N {
    ///     proc call {} { return [::T::who]/[::T::top]/[::T::here]/[::T::setit]/[set v] }
    /// }
    /// puts -nonewline "[::N::call] "
    /// eval {set x hello}
    /// puts $x
    /// ```
    ///
    /// No `jimsh` is installed on this host, so Jim is not covered.
    #[test]
    fn a_braced_literal_script_keeps_the_command_world_and_a_computed_one_does_not() {
        crate::install_surfaces();
        let w123 = |source: &str, release: &str| {
            tcl_diagnostics::analyser::Analyser::new()
                .analyse(source, release)
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
                .count()
        };
        for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for source in [
                "eval {set x hello}\nnosuch\n",
                "proc p {} {uplevel 1 {set y 1}; nosuch}\nproc c {} {p}\nc\n",
                "proc who {} {set r [uplevel 1 {namespace current}]; nosuch}\n\
                 namespace eval ::N {::who}\n",
                "eval {puts a; namespace tail a::b}\nnosuch\n",
                "proc p {} {eval {info level}; nosuch}\np\n",
                "proc g {} {uplevel #0 {set y 1}; nosuch}\ng\n",
            ] {
                assert_eq!(w123(source, release), 1, "{release}: {source}");
            }
            for source in [
                "set s {set x 1}\neval $s\nnosuch\n",
                "proc g {} {uplevel [gets stdin] {set y 1}; nosuch}\ng\n",
            ] {
                assert_eq!(w123(source, release), 0, "{release}: {source}");
            }
        }
    }

    /// Linking a local to another variable cell changes no command lookup,
    /// so a procedure that writes its caller's or the global frame through
    /// `upvar` or `global` leaves the command world closed.
    ///
    /// tclsh 8.4.20, 8.6.18, 9.0.4 and 9.1.0 all print
    /// `1 invalid command name "nosuch" 1 2` for:
    ///
    /// ```tcl
    /// proc setter {} {upvar 1 caller_x x; set x 1}
    /// proc g {} {global gv; set gv 2}
    /// set foo [setter]
    /// g
    /// puts "[catch {nosuch} m] $m $caller_x $gv"
    /// ```
    #[test]
    fn a_variable_link_in_a_called_body_keeps_the_command_world() {
        crate::install_surfaces();
        for release in ["tcl8.4", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for source in [
                "proc setter {} {upvar 1 caller_x x; set x 1}\nset foo [setter]\nnosuch\n",
                "proc g {} {global gv; set gv 2}\ng\nnosuch\n",
            ] {
                let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, release);
                assert_eq!(
                    result
                        .diagnostics
                        .iter()
                        .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
                        .count(),
                    1,
                    "{release}: {source}"
                );
            }
            // A body that links a variable and then defines the command.
            let defines = "proc p {} {global g; proc nosuch {} {}}\np\nnosuch\n";
            let result = tcl_diagnostics::analyser::Analyser::new().analyse(defines, release);
            assert!(
                result
                    .diagnostics
                    .iter()
                    .all(|diagnostic| diagnostic.code != tcl_core_types::DiagCode::W123),
                "{release}"
            );
        }
    }

    /// A catalogued package publishes its export list with its commands, so
    /// a wildcard import brings them in and the bare head keeps its spec.
    ///
    /// tclsh 8.4.20 (tcltest 2.2.11), 8.5.19, 8.6.18, 9.0.4 and 9.1.0
    /// (2.6.0): `package require tcltest; namespace eval ::tcltest
    /// {namespace export}` lists every command the registry catalogues for
    /// the package, `test` and `testConstraint` among them.
    #[test]
    fn a_catalogued_package_import_keeps_the_bare_heads_symbol() {
        crate::install_surfaces();
        for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for head in ["test", "tcltest::test"] {
                let source = format!(
                    "package require tcltest\nnamespace import ::tcltest::*\n\
                     {head} my-case-1 {{verifies}} -body {{ set x 1 }} -result 1\n"
                );
                let result = tcl_diagnostics::analyser::Analyser::new().analyse(&source, release);
                assert_eq!(
                    result.original_symbol_declarations().count(),
                    1,
                    "{release}: {head}"
                );
                assert!(
                    result
                        .diagnostics
                        .iter()
                        .all(|diagnostic| diagnostic.code != tcl_core_types::DiagCode::W123),
                    "{release}: {head}"
                );
            }
        }
    }

    /// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 all print
    /// `rc=1 invalid command name "helper"` then `rc=0 right` for:
    ///
    /// ```tcl
    /// namespace eval n {proc helper {} {return wrong}}
    /// namespace import ::n::*
    /// puts "rc=[catch {helper} m] $m"
    /// namespace eval m {proc helper {} {return right}; namespace export helper}
    /// namespace import ::m::*
    /// puts "rc=[catch {helper} m] $m"
    /// ```
    #[test]
    fn absence_advice_survives_an_import_under_the_stock_preload_on_every_release() {
        crate::install_surfaces();
        let unexported =
            "namespace eval n {proc helper {} {return wrong}}; namespace import ::n::*; helper";
        let exported = "namespace eval m {proc helper {} {return right}; namespace export helper}; namespace import ::m::*; helper";
        // A document that names the autoload index, or replaces the preload
        // command, may give the import something to load: no absence claim.
        let indexed = "set auto_path {}; namespace eval n {proc helper {} {return wrong}}; namespace import ::n::*; helper";
        let replaced = "proc auto_import {pattern} {proc ::helper {} {}}; namespace eval n {proc helper {} {return wrong}}; namespace import ::n::*; helper";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let count = |source: &str| {
                Analyser::new()
                    .analyse(source, dialect)
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| {
                        diagnostic.code.as_str() == "W123"
                            && diagnostic.message.contains("'helper'")
                    })
                    .count()
            };
            assert_eq!(count(unexported), 1, "{dialect}: unexported");
            assert_eq!(count(exported), 0, "{dialect}: exported");
            assert_eq!(count(indexed), 0, "{dialect}: autoload index named");
            assert_eq!(count(replaced), 0, "{dialect}: preload replaced");
        }
    }

    #[test]
    fn unresolved_slot_advice_respects_temporal_deletion_and_custom_fallback() {
        crate::install_surfaces();
        assert_eq!(slot_count("proc p {} {}; p; rename p {}; p", "W123"), 1);
        assert_eq!(
            slot_count("proc unknown args {return handled}; missing", "W123"),
            0
        );
        assert_eq!(slot_count("rename unknown {}; missing", "W123"), 1);
        let diagnostics = slot_diags("missing");
        assert!(
            diagnostics
                .iter()
                .any(|(code, text)| code == "W123" && text.contains("at this source point")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn consumed_command_names_use_the_post_argument_lookup_point() {
        use tcl_binding::signature_scan::types::SignatureCommandLookup;
        crate::install_surfaces();
        for source in [
            "rename missing moved",
            "rename missing {}",
            "info body missing",
        ] {
            assert_eq!(slot_count(source, "W123"), 1, "{source}");
        }
        assert_eq!(slot_count("proc p {} {}; rename p moved", "W123"), 0);
        assert_eq!(slot_count("proc p {} {}; rename p $destination", "W123"), 0);
        assert_eq!(
            slot_count("proc p {} {}; rename p [rename p {}]", "W123"),
            1
        );
        for source in [
            "info commands missing*",
            "namespace which -command missing",
            "interp alias {} later {} missing",
            "lsort -command missing {}",
        ] {
            assert_eq!(slot_count(source, "W123"), 0, "{source}");
        }
        let source = "proc p {} {}; rename p moved";
        let result = Analyser::new().analyse(source, "tcl8.6");
        let occurrence = result
            .command_invocations
            .iter()
            .find(|invocation| {
                invocation.name == "p"
                    && matches!(
                        invocation.lookup,
                        SignatureCommandLookup::ConsumedName { .. }
                    )
            })
            .unwrap();
        assert_eq!(
            occurrence.lookup,
            SignatureCommandLookup::ConsumedName {
                invocation_offset: u32::try_from(source.find("rename").unwrap()).unwrap(),
            }
        );
        assert!(occurrence.resolved_command_reference.is_some());
        assert!(!occurrence.lookup.is_execution_site());
    }

    #[test]
    fn possible_consumed_names_preserve_navigation_without_absence_or_rename_authority() {
        use tcl_binding::signature_scan::types::SignatureCommandLookup;
        crate::install_surfaces();
        // `unknown` is bound to a value the walk cannot fold; unset, its read
        // raises (tclsh 8.6.18 / 9.0.4) and the rename is never possible.
        let source = "set unknown [expr {rand() < 0.5}]; if {$unknown} {rename info original; proc info args {return ordinary}}; info body missing";
        let result = Analyser::new().analyse(source, "tcl8.6");
        // naming.source.native-baseline-conditional-source-roles
        // docs/design/analysis/name-resolution-proofs/native-baseline-conditional-source-roles.md
        assert_eq!(slot_count(source, "W123"), 0);
        let reference = result
            .command_invocations
            .iter()
            .find(|reference| reference.name == "missing")
            .expect("possible native role retains navigation");
        assert!(matches!(
            reference.lookup,
            SignatureCommandLookup::PossibleConsumedName { .. }
        ));
        assert!(!reference.rename_safe);
        assert!(!reference.lookup.is_execution_site());
        assert_eq!(slot_count("info body missing", "W123"), 1);
    }

    #[test]
    fn a_command_above_its_require_is_hinted() {
        crate::install_surfaces();
        let src = "csv::join {a b}\npackage require csv\n";
        assert_eq!(count(src, "H301"), 1, "{:?}", diags(src));
        // The requirement is present, so the missing-require warning must not
        // also fire: the two are disjoint by construction.
        assert_eq!(count(src, "W120"), 0, "{:?}", diags(src));
    }

    #[test]
    fn a_command_below_its_require_is_silent() {
        crate::install_surfaces();
        let src = "package require csv\ncsv::join {a b}\n";
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    /// The semantic view is position-insensitive and stays that way: a call
    /// inside a proc body runs after the file has been sourced, so requiring
    /// at the bottom is correct Tcl. It still *reads* as out of order, which
    /// is the whole point of a hint — but W120 must not fire, because
    /// nothing is missing.
    #[test]
    fn a_deferred_call_above_its_require_is_a_hint_and_not_a_warning() {
        crate::install_surfaces();
        let src = "proc later {} { csv::join {a b} }\npackage require csv\n";
        assert_eq!(count(src, "W120"), 0, "{:?}", diags(src));
        assert_eq!(count(src, "H301"), 1, "{:?}", diags(src));
    }

    #[test]
    fn a_missing_require_stays_w120_and_is_not_also_hinted() {
        crate::install_surfaces();
        let src = "csv::join {a b}\n";
        assert_eq!(count(src, "W120"), 1, "{:?}", diags(src));
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    /// One ordering mistake, one hint — not one per command.
    #[test]
    fn many_commands_above_one_require_hint_once() {
        crate::install_surfaces();
        let src = "csv::join {a b}\ncsv::split x\ncsv::report x\npackage require csv\n";
        assert_eq!(count(src, "H301"), 1, "{:?}", diags(src));
    }

    /// The package's own implementation file requires nothing of itself.
    #[test]
    fn a_providing_file_is_silent() {
        crate::install_surfaces();
        let src = "csv::join {a b}\npackage provide csv 1.0\npackage require csv\n";
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    /// Inside a guarded branch there is no unconditional "before" to be
    /// after, so the ordering claim cannot be made.
    #[test]
    fn a_conditional_require_anchors_nothing() {
        crate::install_surfaces();
        let src = "csv::join {a b}\nif {$x} { package require csv }\n";
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    #[test]
    fn the_hint_is_off_when_disabled() {
        crate::install_surfaces();
        let src = "csv::join {a b}\npackage require csv\n";
        let out = Analyser::with_disabled_diagnostics(["H301".to_owned()].into_iter().collect())
            .analyse(src, "tcl8.6");
        assert!(
            !out.diagnostics.iter().any(|d| d.code.as_str() == "H301"),
            "{:?}",
            out.diagnostics
        );
    }
    #[test]
    fn original_package_advice_distinguishes_queries_and_genuine_source_provisions() {
        crate::install_surfaces();
        // naming.diagnostic.original-package-source-advice
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-package-source-advice.md
        assert_eq!(count("package provide csv\ncsv::join {a b}", "W120"), 1);
        assert_eq!(count("package provide csv 1\ncsv::join {a b}", "W120"), 0);
        assert_eq!(
            count(
                "namespace eval csv {proc join args {return local}}\ncsv::join {a b}",
                "W120"
            ),
            0
        );
        let source = "csv::join {a b}";
        let result = Analyser::new().analyse(source, "tcl8.6");
        let diagnostic = result
            .diagnostics
            .iter()
            .find(|d| d.code == tcl_core_types::DiagCode::W120)
            .unwrap();
        let subject = diagnostic.registry_source().unwrap();
        assert_eq!(subject.required_package(), Some("csv"));
        assert_eq!(
            subject.kind(),
            tcl_diagnostics::analyser::RegistrySourceDiagnosticKind::PackageRequirement
        );
        assert_eq!(diagnostic.required_package_key().unwrap().bytes(), b"csv");
        assert!(subject.words().matches_source(
            &tcl_lexer::SourceImage::document(source),
            result.body_lexer_config.unwrap()
        ));
    }

    #[test]
    fn package_source_advice_is_one_finding_per_original_source() {
        crate::install_surfaces();
        // naming.diagnostic.original-package-source-advice
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-package-source-advice.md
        for source in ["csv::join {a b}", "csv::join {a b}\npackage require csv"] {
            let original = Analyser::new().analyse(source, "tcl8.6");
            let expected = original
                .diagnostics
                .iter()
                .filter(|d| matches!(d.code.as_str(), "W120" | "H301"))
                .map(|d| (d.code, d.span))
                .collect::<Vec<_>>();
            assert_eq!(expected.len(), 1);
        }
    }

    #[test]
    fn reviewed_command_suggestions_keep_original_word_extent_and_full_context() {
        crate::install_surfaces();
        // naming.diagnostic.original-command-suggestion-source
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-suggestion-source.md
        let source = "{puta} hi";
        let result = Analyser::new().analyse(source, "tcl8.6");
        let diagnostic = result
            .diagnostics
            .iter()
            .find(|d| d.code == tcl_core_types::DiagCode::W123)
            .unwrap();
        let [fix] = diagnostic.fixes.as_slice() else {
            panic!("one reviewed suggestion: {:?}", diagnostic.fixes);
        };
        assert_eq!(&source[fix.span.as_range()], "{puta}");
        assert_eq!(fix.new_text, "puts");
        let image = tcl_lexer::SourceImage::document(&fix.new_text);
        let end = u32::try_from(image.len()).unwrap();
        let parsed = tcl_lexer::native_script_words_in(
            image,
            tcl_lexer::Span::new(0, end),
            result.body_lexer_config.unwrap(),
        )
        .unwrap();
        assert_eq!(parsed.commands.len(), 1);
        assert_eq!(parsed.commands[0].words.len(), 1);
        // The candidate set follows the command surface: `dict` is a Tcl 8.5
        // command, so Tcl 8.4 cannot suggest it and 8.6 can.
        let suggests = |dialect: &str| {
            Analyser::new()
                .analyse("dikt a", dialect)
                .diagnostics
                .iter()
                .any(|d| d.code == tcl_core_types::DiagCode::W123 && d.message.contains("'dict'"))
        };
        assert!(suggests("tcl8.6"));
        assert!(!suggests("tcl8.4"));
    }
}

mod original_parent_subject_tests {

    use tcl_diagnostics::analyser::Analyser;
    #[test]
    fn original_unresolved_subjects_keep_default_and_supplied_file_configuration() {
        crate::install_surfaces();
        // naming.diagnostic.original-math-function-subject
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-math-function-subject.md
        // Original diagnostic operands; no runtime absence/dispatch authority.
        let mut prepared = Analyser::new();
        let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
        for supplied in [None, Some(input.clone())] {
            let analyser = supplied.map_or_else(Analyser::new, |input| {
                Analyser::new().with_resolved_input(input)
            });
            let source = "\u{feff}missing_original_command arg\nexpr {missing_original_math()}";
            let mut analyser = analyser;
            let result = analyser.analyse(source, "tcl9.1");
            // #2427: with no autoload index in view the undefined command
            // defines nothing, so the following expression keeps its occurrence.
            let unresolved: Vec<&str> = result
                .diagnostics
                .iter()
                .filter(|d| d.code == tcl_core_types::DiagCode::W123)
                .map(|d| &source[d.span.as_range()])
                .collect();
            assert_eq!(
                unresolved,
                ["missing_original_command", "missing_original_math"]
            );
            // This independent first expression retains the actual math operand
            // without a preceding unknown command.
            let math_source = "\u{feff}expr {missing_original_math()}";
            let result = analyser.analyse(math_source, "tcl9.1");
            let unresolved: Vec<&str> = result
                .diagnostics
                .iter()
                .filter(|d| d.code == tcl_core_types::DiagCode::W123)
                .map(|d| &math_source[d.span.as_range()])
                .collect();
            assert_eq!(unresolved, ["missing_original_math"]);
        }
    }
}

mod diagnostic_presence_controls {

    use tcl_diagnostics::analyser::Analyser;
    #[test]
    fn actual_presence_suppresses_absence_without_a_target_allocation() {
        crate::install_surfaces();
        // tclsh8.6.18/9.0.4: `local` runs, `absent` raises invalid command
        // name "absent". Both heads are references; only `absent` warns.
        let source = "proc local {} {}; local; absent";
        let result = Analyser::new().analyse(source, "tcl8.6");
        for (name, absent) in [("local", false), ("absent", true)] {
            let invocation = result
                .command_invocations
                .iter()
                .find(|invocation| invocation.name == name)
                .unwrap_or_else(|| panic!("`{name}` is a reference"));
            let warned = result.diagnostics.iter().any(|d| {
                d.code == tcl_core_types::DiagCode::W123
                    && d.span.start() == invocation.range.start()
            });
            assert_eq!(warned, absent, "{name}: {:?}", result.diagnostics);
        }
    }
}
