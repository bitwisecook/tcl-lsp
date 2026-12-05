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
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_workspace::workspace_index::WorkspaceIndex;
    use tcl_ide_workspace::workspace_symbols::*;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = tcl_irules::analyser();
        a.analyse(source, "tcl8.6").clone()
    }

    /// One document indexed under `file:///a.tcl`, queried for `query`.
    fn symbols(source: &str, query: &str) -> Vec<IndexedWorkspaceSymbol> {
        let analysis = analyse(source);
        let mut index = WorkspaceIndex::new();
        index.add_document("file:///a.tcl", &analysis);
        index.symbols_matching(query, MAX_WORKSPACE_SYMBOL_RESULTS)
    }

    #[test]
    fn original_workspace_symbols_preserve_opaque_owners_and_ignore_reporting_maps() {
        super::super::install_surfaces();
        // Implementation contract: naming.editor.original-indexed-source-location
        // docs/design/analysis/name-resolution-proofs/original-indexed-source-location.md
        let source = r"proc p\uD800 {} {}; proc p\uD801 {} {}";
        let analysis = analyse(source);
        let mut index = WorkspaceIndex::new();
        index.add_document("file:///first.tcl", &analysis);
        index.add_document("file:///second.tcl", &analysis);
        let symbols = index.symbols_matching("p", 100);
        assert_eq!(symbols.len(), 4);
        assert_ne!(symbols[0].name, symbols[1].name);
        assert_eq!(symbols[0].uri, "file:///first.tcl");
        assert_eq!(symbols[2].uri, "file:///second.tcl");
        for symbol in &symbols {
            let owner = symbol.original_location.as_ref().unwrap();
            assert_eq!(owner.uri(), symbol.uri);
            assert_eq!(
                owner.validated_span(source, &analysis),
                Some(symbol.name_span)
            );
            let changed = source.replace("D800", "D802");
            assert!(owner.validated_span(&changed, &analysis).is_none());
            let foreign = tcl_irules::analyser().analyse(source, "tcl9.1");
            assert!(owner.validated_span(source, &foreign).is_none());
        }
        index.remove_document("file:///first.tcl");
        assert_eq!(index.symbols_matching("p", 100).len(), 2);
    }

    #[test]
    fn original_vendor_workspace_headers_retain_unknown_units_and_source_currency() {
        super::super::install_surfaces();
        // Implementation contract: naming.vendor.original-source-declaration-consumers
        // docs/design/analysis/name-resolution-proofs/vendor-original-source-declaration-consumers.md
        let source = "proc helper {} {}\nproc p\\uD800 {} {}\n";
        let analysis = tcl_irules::analyser().analyse(source, "f5-iapps");
        let mut index = WorkspaceIndex::new();
        index.add_document("file:///application.tcl", &analysis);
        let symbols = index.symbols_matching("", 100);
        assert_eq!(symbols.len(), 2);
        assert!(symbols.iter().any(|symbol| symbol.name == "helper"));
        assert!(symbols.iter().any(|symbol| symbol.name == r"p\uD800"));
        for symbol in symbols {
            let owner = symbol.original_location.unwrap();
            assert_eq!(
                owner.validated_span(source, &analysis),
                Some(symbol.name_span)
            );
            let changed = source.replace("helper", "helpex");
            assert!(owner.validated_span(&changed, &analysis).is_none());
            let other = tcl_irules::analyser().analyse(source, "f5-irules");
            assert!(owner.validated_span(source, &other).is_none());
        }
    }

    #[test]
    fn original_registry_workspace_symbols_use_selected_source_cards_after_ui_clear() {
        super::super::install_surfaces();
        // Implementation contract: naming.editor.original-indexed-source-location
        // docs/design/analysis/name-resolution-proofs/original-indexed-source-location.md
        let source = "tcltest::test sample-case {detail} {return pass} pass";
        let analysis = analyse(source);
        let mut index = WorkspaceIndex::new();
        index.add_document("file:///cases.tcl", &analysis);
        let symbols = index.symbols_matching("sample-case", 100);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].kind, WorkspaceSymbolKind::Test);
        let owner = symbols[0].original_location.as_ref().unwrap();
        assert_eq!(
            owner.validated_span(source, &analysis),
            Some(symbols[0].name_span)
        );
        let changed = source.replace("sample-case", "samplx-case");
        assert!(owner.validated_span(&changed, &analysis).is_none());
        index.remove_document("file:///cases.tcl");
        assert_eq!(
            index.symbols_matching("", 100),
            [] as [tcl_ide_workspace::workspace_symbols::IndexedWorkspaceSymbol; 0]
        );
    }

    #[test]
    fn empty_query_returns_all_symbols() {
        super::super::install_surfaces();
        let syms = symbols("proc alpha {} {}\nproc beta {} {}\n", "");
        assert_eq!(syms.len(), 2);
    }

    #[test]
    fn query_filters_by_substring_case_insensitive() {
        super::super::install_surfaces();
        let syms = symbols("proc alpha {} {}\nproc beta {} {}\n", "Alp");
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].name, "alpha");
    }

    #[test]
    fn namespace_container_uses_constructed_name_codec() {
        super::super::install_surfaces();
        for (name, expected) in [
            ("::foo", "::"),
            ("::a::b", "::a"),
            ("::::::", ":::"),
            ("::foo::", "::foo"),
        ] {
            assert_eq!(tcl_syntax::naming::key_holder_and_tail(name).0, expected);
        }
    }

    #[test]
    fn a_qualified_name_matches_the_query_too() {
        super::super::install_surfaces();
        let syms = symbols("namespace eval util { proc helper {} {} }\n", "util::help");
        assert_eq!(syms.len(), 1, "{syms:?}");
        assert_eq!(syms[0].name, "helper");
        assert_eq!(syms[0].container_name.as_deref(), Some("::util"));
    }

    #[test]
    fn qualified_colon_run_names_keep_their_workspace_container() {
        super::super::install_surfaces();
        let syms = symbols(
            "namespace eval a:::b {}\nproc a::b::q {} {}\nproc : {} {}\nproc foo::: {} {}\n",
            "q",
        );
        assert_eq!(syms.len(), 1, "{syms:?}");
        assert_eq!(syms[0].name, "q");
        assert_eq!(syms[0].container_name.as_deref(), Some("::a::b"));
    }

    // class methods

    #[test]
    fn class_methods_surface_as_workspace_symbols() {
        super::super::install_surfaces();
        let syms = symbols(
            "oo::class create MyClass {\n\
                 method greet {} {}\n\
                 method farewell {} {}\n\
             }\n",
            "",
        );
        let by_name: std::collections::HashMap<&str, &IndexedWorkspaceSymbol> =
            syms.iter().map(|s| (s.name.as_str(), s)).collect();
        assert!(by_name.contains_key("MyClass"), "{syms:?}");
        assert!(by_name.contains_key("greet"), "{syms:?}");
        assert!(by_name.contains_key("farewell"), "{syms:?}");
        assert_eq!(by_name["MyClass"].kind, WorkspaceSymbolKind::Class);
        assert_eq!(by_name["greet"].kind, WorkspaceSymbolKind::Method);
        assert_eq!(
            by_name["greet"].container_name.as_deref(),
            Some("::MyClass")
        );
    }

    #[test]
    fn classmethod_surfaces_with_method_kind() {
        super::super::install_surfaces();
        let source = "oo::class create MyClass {\n\
                 classmethod factory {} {}\n\
             }\n";
        let analysis = tcl_irules::analyser().analyse(source, "tcl9.0");
        let index = WorkspaceIndex::from_documents([("file:///class.tcl", &analysis)]);
        let syms = index.symbols_matching("factory", MAX_WORKSPACE_SYMBOL_RESULTS);
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].name, "factory");
        assert_eq!(syms[0].kind, WorkspaceSymbolKind::Method);
        let earlier = tcl_irules::analyser().analyse(source, "tcl8.6");
        assert!(earlier.original_class_declarations().all(|class| {
            class
                .metadata()
                .original_members
                .declarations()
                .all(|member| member.original_name_input().bytes() != b"factory")
        }));
        let earlier_index = WorkspaceIndex::from_documents([("file:///class.tcl", &earlier)]);
        assert_eq!(
            earlier_index.symbols_matching("factory", MAX_WORKSPACE_SYMBOL_RESULTS),
            [] as [tcl_ide_workspace::workspace_symbols::IndexedWorkspaceSymbol; 0]
        );
    }

    #[test]
    fn constructor_surfaces_with_constructor_kind() {
        super::super::install_surfaces();
        let syms = symbols(
            "oo::class create MyClass {\n\
                 constructor {arg} {}\n\
             }\n",
            "constructor",
        );
        let ctors: Vec<&IndexedWorkspaceSymbol> = syms
            .iter()
            .filter(|s| s.kind == WorkspaceSymbolKind::Constructor)
            .collect();
        assert_eq!(ctors.len(), 1, "{syms:?}");
        assert_eq!(ctors[0].name, "constructor");
        assert_eq!(ctors[0].container_name.as_deref(), Some("::MyClass"));
    }

    #[test]
    fn query_matches_method_substring() {
        super::super::install_surfaces();
        let syms = symbols(
            "oo::class create MyClass {\n\
                 method greetUser {} {}\n\
                 method farewell {} {}\n\
             }\n",
            "greet",
        );
        let labels: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
        assert!(labels.contains(&"greetUser"), "{syms:?}");
        assert!(!labels.contains(&"farewell"), "{syms:?}");
    }

    // tcltest `test` cases surface as workspace symbols.

    #[test]
    fn tcltest_test_surfaces_as_workspace_symbol() {
        super::super::install_surfaces();
        let syms = symbols(
            "package require tcltest\n\
             namespace import ::tcltest::*\n\
             test find-me-1 {desc} -body { set x 1 } -result 1\n",
            "find-me",
        );
        let hit = syms
            .iter()
            .find(|s| s.name == "find-me-1")
            .unwrap_or_else(|| panic!("test not found in {syms:?}"));
        assert_eq!(hit.kind, WorkspaceSymbolKind::Test);
    }

    #[test]
    fn constraint_and_matcher_surface_with_own_kinds() {
        super::super::install_surfaces();
        let syms = symbols(
            "package require tcltest\n\
             namespace import ::tcltest::*\n\
             testConstraint slowNet 1\n\
             customMatch approxEq ::approx\n",
            "",
        );
        let by_name: std::collections::HashMap<&str, &IndexedWorkspaceSymbol> =
            syms.iter().map(|s| (s.name.as_str(), s)).collect();
        assert_eq!(
            by_name.get("slowNet").map(|s| s.kind),
            Some(WorkspaceSymbolKind::Constant),
            "{syms:?}"
        );
        assert_eq!(
            by_name.get("approxEq").map(|s| s.kind),
            Some(WorkspaceSymbolKind::Operator),
            "{syms:?}"
        );
    }

    #[test]
    fn test_case_in_namespace_has_container() {
        super::super::install_surfaces();
        let syms = symbols(
            "package require tcltest\n\
             namespace eval suite {\n\
                 tcltest::test scoped-1 {desc} -body { set x 1 } -result 1\n\
             }\n",
            "scoped",
        );
        let hit = syms
            .iter()
            .find(|s| s.name == "scoped-1")
            .unwrap_or_else(|| panic!("scoped test not found in {syms:?}"));
        assert_eq!(hit.kind, WorkspaceSymbolKind::Test);
        assert_eq!(hit.container_name.as_deref(), Some("::suite"));
    }

    /// A document the editor never opened — only scanned into the index — is
    /// searchable.  A handler that walked the *open-document* map would leave
    /// every symbol in an unopened file invisible to Ctrl+T.
    #[test]
    fn symbols_come_from_every_indexed_document_not_only_open_ones() {
        super::super::install_surfaces();
        let a = analyse("proc opened_one {} {}\n");
        let b = analyse("proc never_opened {} {}\n");
        let mut index = WorkspaceIndex::new();
        index.add_document("file:///open.tcl", &a);
        index.add_document("file:///scanned.tcl", &b);
        let syms = index.symbols_matching("never_opened", MAX_WORKSPACE_SYMBOL_RESULTS);
        assert_eq!(syms.len(), 1, "{syms:?}");
        assert_eq!(syms[0].uri, "file:///scanned.tcl");
    }

    /// The cap bounds the answer, and it bounds it *by document*
    /// — a truncated result is a prefix of the workspace, not a prefix of one
    /// symbol table.
    #[test]
    fn the_result_cap_holds_and_truncates_by_document() {
        super::super::install_surfaces();
        let mut index = WorkspaceIndex::new();
        for doc in 0..10 {
            let src = (0..10).fold(String::new(), |mut src, n| {
                use std::fmt::Write;
                let _ = writeln!(src, "proc p{doc}_{n} {{}} {{}}");
                src
            });
            let analysis = analyse(&src);
            index.add_document(&format!("file:///d{doc}.tcl"), &analysis);
        }
        assert_eq!(index.symbols_matching("", 100).len(), 100);
        let capped = index.symbols_matching("", 25);
        assert_eq!(capped.len(), 25);
        let uris: std::collections::BTreeSet<&str> =
            capped.iter().map(|s| s.uri.as_str()).collect();
        assert_eq!(
            uris,
            ["file:///d0.tcl", "file:///d1.tcl", "file:///d2.tcl"]
                .into_iter()
                .collect(),
        );
    }
}
