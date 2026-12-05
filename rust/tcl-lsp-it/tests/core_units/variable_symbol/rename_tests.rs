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

use crate::edit_host::analyse_after;
use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_edit::rename_safety::RenameRefusal;
use tcl_ide_edit::variable_rename::original_variable_rename_edits;
use tcl_lexer::{LineIndex, SourceImage, Utf16Col};

fn byte_offset_at(index: &LineIndex, source: &str, line: u32, character: u32) -> u32 {
    index.offset_at_utf16(line, Utf16Col::new(character), source)
}

mod tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn apply(
        source: &str,
        analysis: &AnalysisResult,
        symbol: &SignatureSourceVariableSymbol,
    ) -> Result<String, RenameRefusal> {
        let index = LineIndex::new(source);
        let mut edits =
            original_variable_rename_edits(source, analysis, symbol, "changed", &analyse_after)?
                .into_iter()
                .map(|edit| {
                    let start = super::byte_offset_at(
                        &index,
                        source,
                        edit.range.start_line,
                        edit.range.start_character,
                    ) as usize;
                    let end = super::byte_offset_at(
                        &index,
                        source,
                        edit.range.end_line,
                        edit.range.end_character,
                    ) as usize;
                    (start, end, edit.new_text)
                })
                .collect::<Vec<_>>();
        edits.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
        let mut after = source.to_owned();
        for (start, end, text) in edits {
            after.replace_range(start..end, &text);
        }
        Ok(after)
    }

    fn selected(
        source: &str,
        analysis: &AnalysisResult,
        at: &str,
    ) -> SignatureSourceVariableSymbol {
        let offset = u32::try_from(source.find(at).unwrap()).unwrap();
        analysis
            .original_variable_symbol_in_source(
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap(),
                offset,
            )
            .unwrap()
            .symbol()
            .clone()
    }

    #[test]
    fn original_variable_rename_keeps_opaque_siblings_and_array_indices() {
        crate::common::install_surfaces();
        // Implementation contract: naming.editor.original-variable-rename-opaque-root
        // docs/design/analysis/name-resolution-proofs/editor-original-variable-rename-opaque-root.md
        let source = r"set ::N::v\uD800(k) 1; set ::N::v\uD801 2; info exists ::N::v\uD800(k)";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let symbol = selected(source, &analysis, r"::N::v\uD800");
        assert_eq!(
            apply(source, &analysis, &symbol).unwrap(),
            r"set ::N::changed(k) 1; set ::N::v\uD801 2; info exists ::N::changed(k)"
        );
    }

    #[test]
    fn original_variable_rename_preserves_lexical_braces_and_separate_array_index() {
        crate::common::install_surfaces();
        // Implementation contract: naming.editor.original-variable-rename-lexical-geometry
        // docs/design/analysis/name-resolution-proofs/editor-original-variable-rename-lexical-geometry.md
        let source = "set ::N::a(k) 1; list $::N::a(k) ${::N::a(k)}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let symbol = selected(source, &analysis, "::N::a(k)");
        assert_eq!(
            apply(source, &analysis, &symbol).unwrap(),
            "set ::N::changed(k) 1; list $::N::changed(k) ${::N::changed(k)}"
        );
    }

    #[test]
    fn original_variable_rename_uses_authentic_local_frame_and_refuses_stale_or_colliding_sources()
    {
        crate::common::install_surfaces();
        // Implementation contract: naming.editor.original-variable-rename-frame-currency
        // docs/design/analysis/name-resolution-proofs/editor-original-variable-rename-frame-currency.md
        let source = "proc p {} {set local 1; list $local}; proc q {} {set local 2; list $local}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let symbol = selected(source, &analysis, "local 1");
        assert_eq!(
            apply(source, &analysis, &symbol).unwrap(),
            "proc p {} {set changed 1; list $changed}; proc q {} {set local 2; list $local}"
        );
        assert!(apply(&source.replace("local 1", "other 1"), &analysis, &symbol).is_err());
        let colliding = "set local 1; set changed 2; list $local";
        let analysis = Analyser::new().analyse(colliding, "tcl8.6");
        let symbol = selected(colliding, &analysis, "local 1");
        assert!(apply(colliding, &analysis, &symbol).is_err());
    }

    #[test]
    fn original_variable_rename_accounts_for_derived_and_independent_alias_reads() {
        crate::common::install_surfaces();
        // Implementation contract: naming.editor.original-variable-rename-alias-coverage
        // docs/design/analysis/name-resolution-proofs/editor-original-variable-rename-alias-coverage.md
        let source = "namespace eval ::N {variable v 1}; proc p {} {global ::N::v; list $v}; proc q {} {upvar #0 ::N::v alias; list $alias}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let symbol = selected(source, &analysis, "v 1");
        assert_eq!(
            apply(source, &analysis, &symbol).unwrap(),
            "namespace eval ::N {variable changed 1}; proc p {} {global ::N::changed; list $changed}; proc q {} {upvar #0 ::N::changed alias; list $alias}"
        );
    }
}

mod afterimage_source_intent_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn rename(source: &str, old: &[u8], new: &str) -> Result<String, RenameRefusal> {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = source.find(std::str::from_utf8(old).unwrap()).unwrap();
        let symbol = analysis
            .original_variable_symbol_in_source(
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap(),
                u32::try_from(offset).unwrap(),
            )
            .unwrap()
            .symbol();
        let edits = original_variable_rename_edits(source, &analysis, symbol, new, &analyse_after)?;
        let index = LineIndex::new(source);
        let mut ranges = edits
            .into_iter()
            .map(|edit| {
                (
                    index.offset_at_utf16(
                        edit.range.start_line,
                        tcl_lexer::Utf16Col::new(edit.range.start_character),
                        source,
                    ) as usize,
                    index.offset_at_utf16(
                        edit.range.end_line,
                        tcl_lexer::Utf16Col::new(edit.range.end_character),
                        source,
                    ) as usize,
                    edit.new_text,
                )
            })
            .collect::<Vec<_>>();
        ranges.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
        let mut after = source.to_owned();
        for (start, end, text) in ranges {
            after.replace_range(start..end, &text);
        }
        Ok(after)
    }

    #[test]
    fn intentional_variable_rename_preserves_actual_local_scope_and_default_topology() {
        crate::common::install_surfaces();
        let source = "# 😀\r\nproc p {} {set value 3; puts $value}\r\nproc other {} {set value 4; puts $value}";
        let after = rename(source, b"value", "total").unwrap();
        assert_eq!(
            after,
            "# 😀\r\nproc p {} {set total 3; puts $total}\r\nproc other {} {set value 4; puts $value}"
        );
        assert!(rename(source, b"value", "café").is_err());
        assert!(rename("proc p {value} {puts $value}", b"value", "args").is_err());
        assert!(rename("proc p {args} {puts $args}", b"args", "value").is_err());
    }

    #[test]
    fn source_rename_keeps_known_alias_and_trace_subject_correspondence_without_observer_absence() {
        crate::common::install_surfaces();
        let source = "set ::actual 1; proc p {} {upvar #0 ::actual local; puts $local}; trace add variable ::actual read observer";
        let after = rename(source, b"actual", "changed").unwrap();
        assert_eq!(
            after,
            "set ::changed 1; proc p {} {upvar #0 ::changed local; puts $local}; trace add variable ::changed read observer"
        );
        let source = "set ::actual 1; proc p {} {global actual; puts $actual}";
        let after = rename(source, b"actual", "changed").unwrap();
        assert_eq!(
            after,
            "set ::changed 1; proc p {} {global changed; puts $changed}"
        );
    }
}

// Item 191: TIP 278. Under C8, an unqualified `set x` in a namespace frame
// writes an existing global `::x` when `ns::x` does not exist (tclsh 8.4–8.6
// print `::x=local` for `tcl9-changes/t18`; 9.0 and 9.1 create `ns::x`).
mod global_fallback_rename_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn rename(profile: &str, source: &str, at: &str, new: &str) -> Result<String, RenameRefusal> {
        let analysis = Analyser::new().analyse(source, profile);
        let offset = u32::try_from(source.find(at).unwrap()).unwrap();
        let symbol = analysis
            .original_variable_symbol_in_source(
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap(),
                offset,
            )
            .unwrap()
            .symbol()
            .clone();
        let index = LineIndex::new(source);
        let mut ranges =
            original_variable_rename_edits(source, &analysis, &symbol, new, &analyse_after)?
                .into_iter()
                .map(|edit| {
                    (
                        byte_offset_at(
                            &index,
                            source,
                            edit.range.start_line,
                            edit.range.start_character,
                        ) as usize,
                        byte_offset_at(
                            &index,
                            source,
                            edit.range.end_line,
                            edit.range.end_character,
                        ) as usize,
                        edit.new_text,
                    )
                })
                .collect::<Vec<_>>();
        ranges.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
        let mut after = source.to_owned();
        for (start, end, text) in ranges {
            after.replace_range(start..end, &text);
        }
        Ok(after)
    }

    const T18: &str = "set ::x global\nnamespace eval ns { set x local }\nputs $::x\n";
    const C8: [&str; 3] = ["tcl8.4", "tcl8.5", "tcl8.6"];
    const TCL9: [&str; 2] = ["tcl9.0", "tcl9.1"];
    /// The renamed source's analysis found an occurrence bound elsewhere.
    const REANALYSIS: &str = "the generated rename does not preserve";

    fn refused(profile: &str, source: &str, at: &str, new: &str) -> String {
        rename(profile, source, at, new)
            .expect_err(&format!("{profile}: {source:?} -> {new}"))
            .reason
    }

    #[test]
    fn c8_rename_includes_the_namespace_eval_fallback_write() {
        crate::common::install_surfaces();
        for profile in C8 {
            for at in ["::x global", "x local"] {
                assert_eq!(
                    rename(profile, T18, at, "y").as_deref(),
                    Ok("set ::y global\nnamespace eval ns { set y local }\nputs $::y\n"),
                    "{profile} from {at:?}"
                );
            }
        }
    }

    #[test]
    fn tcl9_rename_excludes_the_namespace_eval_write() {
        crate::common::install_surfaces();
        for profile in TCL9 {
            assert_eq!(
                rename(profile, T18, "::x global", "y").as_deref(),
                Ok("set ::y global\nnamespace eval ns { set x local }\nputs $::y\n"),
                "{profile}"
            );
        }
    }

    #[test]
    fn c8_rename_refuses_when_the_fallback_would_land_on_an_existing_namespace_variable() {
        crate::common::install_surfaces();
        // tclsh 8.4–8.6: with `ns::y` already present, `set y local` writes
        // `ns::y`, so renaming `::x` to `y` would detach the write.
        let source = "set ::x global\nnamespace eval ns { set ::ns::y 1 }\nnamespace eval ns { set x local }\nputs $::x\n";
        for profile in C8 {
            assert!(
                refused(profile, source, "::x global", "y").starts_with(REANALYSIS),
                "{profile}"
            );
            assert_eq!(
                rename(profile, source, "::x global", "z").as_deref(),
                Ok(
                    "set ::z global\nnamespace eval ns { set ::ns::y 1 }\nnamespace eval ns { set z local }\nputs $::z\n"
                ),
                "{profile}"
            );
        }
        // A `variable y` declaration is refused by the coverage precondition,
        // before any edit is planned.
        let declared = "set ::x global\nnamespace eval ns { variable y 1 }\nnamespace eval ns { set x local }\nputs $::x\n";
        for profile in C8 {
            assert!(
                refused(profile, declared, "::x global", "y").starts_with(
                    "cannot account for every original variable name, alias target and read"
                ),
                "{profile}"
            );
        }
        // `ns::y` created only after the write does not change the hop.
        let later = "set ::x global\nnamespace eval ns { set x local }\nnamespace eval ns { set ::ns::y 1 }\nputs $::x\n";
        assert_eq!(
            rename("tcl8.6", later, "::x global", "y").as_deref(),
            Ok(
                "set ::y global\nnamespace eval ns { set y local }\nnamespace eval ns { set ::ns::y 1 }\nputs $::y\n"
            )
        );
        // Under 9.x the write never reached `::x`; the rename leaves it.
        for profile in TCL9 {
            assert_eq!(
                rename(profile, source, "::x global", "y").as_deref(),
                Ok(
                    "set ::y global\nnamespace eval ns { set ::ns::y 1 }\nnamespace eval ns { set x local }\nputs $::y\n"
                ),
                "{profile}"
            );
        }
    }

    #[test]
    fn c8_rename_of_a_namespace_variable_refuses_a_name_that_would_fall_back() {
        crate::common::install_surfaces();
        // tclsh 8.4–8.6: `set y 1` in `ns` writes the existing `::y`, so
        // renaming `ns::x` to `y` would move its write to `::y`.
        let source = "set ::y g\nnamespace eval ns { set x 1 }\n";
        for profile in C8 {
            assert!(
                refused(profile, source, "x 1", "y").starts_with(REANALYSIS),
                "{profile}"
            );
        }
        for profile in TCL9 {
            assert_eq!(
                rename(profile, source, "x 1", "y").as_deref(),
                Ok("set ::y g\nnamespace eval ns { set y 1 }\n"),
                "{profile}"
            );
        }
    }

    #[test]
    fn c8_rename_to_a_name_an_unrenamed_namespace_write_holds_is_refused() {
        crate::common::install_surfaces();
        // tclsh 8.4–8.6: `set y 1` in `ns` creates `ns::y` while `::y` is
        // absent; renaming `::x` to `y` would make it write `::y` instead.
        let source = "set ::x g\nnamespace eval ns { set y 1 }\nputs $::x\n";
        for profile in C8 {
            assert!(
                refused(profile, source, "::x g", "y").starts_with(REANALYSIS),
                "{profile}"
            );
        }
        for profile in TCL9 {
            assert_eq!(
                rename(profile, source, "::x g", "y").as_deref(),
                Ok("set ::y g\nnamespace eval ns { set y 1 }\nputs $::y\n"),
                "{profile}"
            );
        }
    }

    #[test]
    fn rename_to_an_existing_global_is_refused_in_every_release() {
        crate::common::install_surfaces();
        let source = "set ::x g\nset ::y h\nnamespace eval ns { set x local }\nputs $::x\n";
        for profile in C8.into_iter().chain(TCL9) {
            assert_eq!(
                refused(profile, source, "::x g", "y"),
                "the replacement names another variable in this document",
                "{profile}"
            );
        }
    }

    #[test]
    fn c8_rename_checks_each_namespace_frame_separately() {
        crate::common::install_surfaces();
        // tclsh 8.4–8.6: after renaming to `y`, `ns1`'s write would land on
        // the existing `ns1::y` while `ns2`'s still reaches `::y`.
        let source = "set ::x g\nnamespace eval ns1 { set ::ns1::y 1 }\nnamespace eval ns1 { set x a }\nnamespace eval ns2 { set x b }\nputs $::x\n";
        for profile in C8 {
            assert!(
                refused(profile, source, "::x g", "y").starts_with(REANALYSIS),
                "{profile}"
            );
            assert_eq!(
                rename(profile, source, "::x g", "z").as_deref(),
                Ok(
                    "set ::z g\nnamespace eval ns1 { set ::ns1::y 1 }\nnamespace eval ns1 { set z a }\nnamespace eval ns2 { set z b }\nputs $::z\n"
                ),
                "{profile}"
            );
        }
    }

    #[test]
    fn fallback_reads_follow_the_release() {
        crate::common::install_surfaces();
        // tclsh 8.4–8.6 read `::x` here; 9.0 reports no such variable.
        let source = "set ::x g\nnamespace eval ns { puts $x }\n";
        for profile in C8 {
            assert_eq!(
                rename(profile, source, "::x g", "y").as_deref(),
                Ok("set ::y g\nnamespace eval ns { puts $y }\n"),
                "{profile}"
            );
        }
        for profile in TCL9 {
            assert_eq!(
                rename(profile, source, "::x g", "y").as_deref(),
                Ok("set ::y g\nnamespace eval ns { puts $x }\n"),
                "{profile}"
            );
        }
    }

    #[test]
    fn procedure_locals_are_unaffected_by_the_fallback() {
        crate::common::install_surfaces();
        let source = "set ::y g\nproc p {} { set x 1; return $x }\n";
        for profile in C8.into_iter().chain(TCL9) {
            assert_eq!(
                rename(profile, source, "x 1", "y").as_deref(),
                Ok("set ::y g\nproc p {} { set y 1; return $y }\n"),
                "{profile}"
            );
        }
    }
}
