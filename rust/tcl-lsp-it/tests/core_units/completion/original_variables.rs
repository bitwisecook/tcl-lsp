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
fn items(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    _partial: &str,
    _trigger: char,
) -> Option<Vec<CompletionItem>> {
    let profile = analysis.resolved_profile()?;
    let result = completions(source, line, character, analysis, None, None, profile);
    (!result.is_empty()).then_some(result)
}
mod tests {
    use super::*;
    #[test]
    fn display_labels_preserve_the_validated_variable_edit() {
        crate::install_surfaces();
        for (source, cursor, partial, trigger, label, insertion, end) in [
            (
                "set greeting hello\nputs ${gre",
                10,
                "gre",
                '{',
                "$greeting",
                "${greeting}",
                10,
            ),
            (
                "set greeting hello\nputs ${gre}",
                10,
                "gre",
                '{',
                "$greeting",
                "${greeting}",
                11,
            ),
            (
                "set \"foo-bar\" 1\nputs $",
                6,
                "",
                '$',
                "$foo-bar",
                "${foo-bar}",
                6,
            ),
            (
                "set {first last} 1\nputs $",
                6,
                "",
                '$',
                "$first last",
                "${first last}",
                6,
            ),
            ("set myé 1\nputs ${my", 9, "my", '{', "$myé", "${myé}", 9),
            (
                "set arr(name) 1\nputs ${arr(na",
                13,
                "arr(na",
                '{',
                "$arr(name)",
                "${arr(name)}",
                13,
            ),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let result = items(source, 1, cursor, &analysis, partial, trigger).unwrap();
            let item = result
                .iter()
                .find(|item| item.label == label)
                .expect(source);
            assert_eq!(item.insert_text, insertion);
            assert_eq!(item.filter_text.as_deref(), Some(insertion));
            let edit = item.text_edit.as_ref().unwrap();
            assert_eq!((edit.start_char, edit.end_char), (5, end));
            assert_eq!(edit.new_text, insertion);
            let line = source.lines().nth(1).unwrap();
            let applied = format!(
                "{}{}{}",
                &line[..edit.start_char as usize],
                edit.new_text,
                &line[edit.end_char as usize..]
            );
            assert_eq!(applied, format!("puts {insertion}"));
            assert_eq!(
                items(
                    &format!("{source} "),
                    1,
                    cursor,
                    &analysis,
                    partial,
                    trigger
                )
                .unwrap_or_default(),
                [] as [CompletionItem; 0]
            );
        }
    }
    #[test]
    fn loop_list_candidates_are_conditional_same_frame_source_fields() {
        crate::install_surfaces();
        for body in [
            "dict for {k v} {a 1} {puts $}",
            "foreach {k v} {a 1} {puts $}",
        ] {
            let source = format!("proc p {{}} {{{body}}}");
            let analysis = Analyser::new().analyse(&source, "tcl8.6");
            let offset = u32::try_from(source.find("puts $").unwrap() + 6).unwrap();
            let index = tcl_lexer::LineIndex::new(&source);
            let position = index.position_at_utf16(offset, &source);
            let got = items(
                &source,
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$',
            )
            .unwrap_or_default();
            for name in ["$k", "$v"] {
                assert!(
                    got.iter().any(|item| item.insert_text == name
                        && item.detail.as_deref()
                            == Some("variable — conditional loop-list source candidate")),
                    "{body}: {got:?}"
                );
            }
        }
        for source in [
            r"proc p {} {foreach {a\x62 arr(x)} {} {puts $}}",
            "proc p {} {foreach {k v} {} {}}; proc q {} {puts $}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let offset = u32::try_from(source.find("puts $").unwrap() + 6).unwrap();
            let index = tcl_lexer::LineIndex::new(source);
            let position = index.position_at_utf16(offset, source);
            let got = items(
                source,
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$',
            )
            .unwrap_or_default();
            assert!(
                !got.iter().any(|item| item.detail.as_deref()
                    == Some("variable — conditional loop-list source candidate")),
                "{got:?}"
            );
        }
    }
    #[test]
    fn loop_list_observer_shadow_and_stale_context_stay_conditional() {
        crate::install_surfaces();
        let shadowed = "proc dict args {}; proc p {} {dict for {k v} {} {puts $}}";
        let traced = "proc observe args {}; trace add execution dict enter observe; proc p {} {dict for {k v} {} {puts $}}";
        for (source, shadow) in [(shadowed, true), (traced, false)] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let offset = u32::try_from(source.find("puts $").unwrap() + 6).unwrap();
            let index = tcl_lexer::LineIndex::new(source);
            let position = index.position_at_utf16(offset, source);
            let got = items(
                source,
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$',
            )
            .unwrap_or_default();
            let relevant = got
                .iter()
                .filter(|item| item.insert_text == "$k" || item.insert_text == "$v")
                .collect::<Vec<_>>();
            if shadow {
                assert!(relevant.is_empty(), "{relevant:?}");
            } else {
                assert!(
                    relevant.iter().all(|item| item.detail.as_deref()
                        == Some("variable — conditional loop-list source candidate")),
                    "{relevant:?}"
                );
            }
            let changed = format!("{source} ");
            assert_eq!(
                items(
                    &changed,
                    position.line,
                    position.character.get(),
                    &analysis,
                    "",
                    '$'
                )
                .unwrap_or_default(),
                [] as [CompletionItem; 0]
            );
        }
    }
    #[test]
    fn original_variable_completion_selects_actual_formal_frame_and_alias_spelling() {
        crate::install_surfaces();
        // Implementation contract: naming.compiler.original-variable-alias-source-schema
        // docs/design/analysis/name-resolution-proofs/original-variable-alias-source-schema.md
        // Implementation contract: naming.variable.original-body-cursor-frame
        // docs/design/analysis/name-resolution-proofs/original-body-cursor-frame.md
        let source = "set shared 1\nproc first {argument} {set local 1; global shared; upvar #0 shared link; puts $}\nproc second {other} {set foreign 1}\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let offset = u32::try_from(source.find("puts $").unwrap() + "puts $".len()).unwrap();
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
        let completed = items(
            source,
            position.line,
            position.character.get(),
            &analysis,
            "",
            '$',
        )
        .unwrap();
        let names = completed
            .iter()
            .map(|item| item.insert_text.as_str())
            .collect::<Vec<_>>();
        for expected in ["$argument", "$local", "$shared", "$link", "$::shared"] {
            assert!(names.contains(&expected), "{expected}: {names:?}");
        }
        assert!(
            !names.contains(&"$other") && !names.contains(&"$foreign"),
            "{names:?}"
        );
        assert_eq!(
            items(
                &format!("{source} "),
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$'
            )
            .unwrap_or_default(),
            [] as [CompletionItem; 0]
        );
    }
    #[test]
    fn original_variable_completion_uses_static_array_indices_without_reporting_maps() {
        crate::install_surfaces();
        let source = "set arr(first) 1\nset arr(second) 2\nputs $arr(f)\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let offset = u32::try_from(source.find("$arr(f").unwrap() + "$arr(f".len()).unwrap();
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
        let completed = items(
            source,
            position.line,
            position.character.get(),
            &analysis,
            "arr(f",
            '$',
        )
        .unwrap();
        assert_eq!(completed.len(), 1, "{completed:?}");
        assert_eq!(completed[0].insert_text, "$arr(first)");
        assert_eq!(completed[0].text_edit.as_ref().unwrap().end_char, 12);
    }
    #[test]
    fn original_vendor_variable_completion_uses_authentic_body_and_formal_source_advice() {
        crate::install_surfaces();
        // Implementation contract: naming.vendor.original-source-declaration-consumers
        // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
        let source = "proc first {argument} {set local 1; set v\\uD800 2; puts $}\nproc second {other} {set foreign 1}\n";
        let analysis = Analyser::new().analyse(source, "f5-iapps");
        assert!(analysis.has_original_vendor_source_names());
        let offset = u32::try_from(source.find("puts $").unwrap() + "puts $".len()).unwrap();
        let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
        let completed = items(
            source,
            position.line,
            position.character.get(),
            &analysis,
            "",
            '$',
        )
        .unwrap();
        let names = completed
            .iter()
            .map(|item| item.insert_text.as_str())
            .collect::<Vec<_>>();
        assert!(names.contains(&"${argument}"), "{names:?}");
        assert!(names.contains(&"${local}"), "{names:?}");
        assert!(
            !names.contains(&"${other}") && !names.contains(&"${foreign}"),
            "{names:?}"
        );
        assert!(names.iter().all(|name| !name.contains("D800")));
        assert_eq!(
            items(
                &format!("{source} "),
                position.line,
                position.character.get(),
                &analysis,
                "",
                '$'
            )
            .unwrap_or_default(),
            [] as [CompletionItem; 0]
        );
    }
}
mod write_advice_tests {
    use super::*;
    #[test]
    fn original_conditional_write_candidates_require_a_genuine_home_and_current_source() {
        crate::install_surfaces();
        let source = "set own 1\nputs $o\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            analysis
                .original_variable_write_advice
                .iter()
                .any(|advice| {
                    advice.original_name_input().bytes() == b"own"
                        && advice.original_namespace().is_some()
                })
        );
        analysis.original_variable_symbols.clear();
        analysis.global_scope.variables.clear();
        let candidates = items(source, 1, 7, &analysis, "o", '$').unwrap();
        assert_eq!(
            candidates
                .iter()
                .map(|item| item.insert_text.as_str())
                .collect::<Vec<_>>(),
            ["$own"]
        );
        assert_eq!(
            candidates[0].detail.as_deref(),
            Some("variable — conditional write-name candidate")
        );
        assert_eq!(
            items(&format!("# displaced\n{source}"), 2, 7, &analysis, "o", '$').unwrap_or_default(),
            [] as [CompletionItem; 0]
        );
        analysis.original_variable_write_advice.clear();
        assert_eq!(
            items(source, 1, 7, &analysis, "o", '$').unwrap_or_default(),
            [] as [CompletionItem; 0]
        );
    }
}
