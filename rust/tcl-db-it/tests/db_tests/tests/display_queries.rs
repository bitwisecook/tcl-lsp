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

//! The outline, folding ranges and semantic tokens against their direct computations, and the project token indexes.

use tcl_ide_tokens::semantic_tokens::standalone_token_analysis;
use tcl_lexer::LexerConfig;
use tcl_lsp_session::display_queries::semantic_tokens;
use tcl_lsp_session::display_queries::semantic_tokens_project;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::ingress::{resolve_environment, static_context_for_profile};

use super::*;
use tcl_ide_symbols::document_symbols::document_symbols_from_analysis;
use tcl_ide_symbols::folding::folding_ranges_with_analysis;
use tcl_ide_tokens::legend_token_types;
use tcl_ide_tokens::semantic_tokens::{TokenAnalysis, TokenHighlighter, WorkspaceTokenFacts};

fn standalone_tokens(source: &str, dialect: &str, db: &TclDatabase) -> SemanticTokens {
    let profile = resolve_environment(dialect).analyser_profile();
    let registry = db.registry(dialect);
    let standalone = standalone_token_analysis(source, profile, registry.facts());
    TokenHighlighter::default().full(source, None, TokenAnalysis::Standalone(&standalone))
}

fn original_db_token_is_variable(
    tokens: &SemanticTokens,
    image: &str,
    needle: &str,
    variable: u32,
) -> bool {
    let offset = u32::try_from(image.rfind(needle).unwrap()).unwrap();
    let target = tcl_lexer::LineIndex::new(image).position_at_utf16(offset, image);
    let mut line = 0;
    let mut column = 0;
    tokens.data.as_chunks::<5>().0.iter().any(|entry| {
        if entry[0] == 0 {
            column += entry[1];
        } else {
            line += entry[0];
            column = entry[1];
        }
        line == target.line
            && column <= target.character.get()
            && target.character.get() < column + entry[2]
            && entry[3] == variable
    })
}

#[test]
fn original_db_token_roles_keep_opaque_declarations_and_full_caller_currency() {
    // Implementation contract: naming.database.original-token-role-consumer
    // docs/design/analysis/name-resolution-proofs/database-original-token-role-consumer.md
    crate::common::install_surfaces();
    let source = r"proc p\uD800 {target} {upvar 1 $target cell; set cell 1}
proc p\uD801 {target} {return $target}
p\uD800 written
p\uD801 ordinary";
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, source.to_owned(), "tcl8.6".to_owned(), None);
    let project = Project::new(&db, vec![file]);
    let facts = file_token_facts(&db, file);
    let roles = project_proc_var_index(&db, project);
    assert!(
        !facts.proc_roles.is_empty(),
        "the retained writer declaration has a role"
    );
    assert_eq!(facts.proc_roles, *roles);
    let mut analysis = (*file_analysis_incremental(&db, file, cfg(&db))).clone();
    analysis.all_procs.clear();
    analysis.superseded_procs.clear();
    for invocation in &mut analysis.command_invocations {
        invocation.name = "REPORT-COLLISION".to_owned();
        invocation.resolution_candidates = vec!["REPORT-COLLISION".to_owned()];
    }
    let unit = document_compilation_unit(&db, file);
    let render = |image: &str, current: &AnalysisResult| {
        TokenHighlighter::default().full(
            image,
            Some(&unit),
            TokenAnalysis::Workspace {
                facts: WorkspaceTokenFacts {
                    proc_roles: Some(&roles),
                    analysis: Some(current),
                    ..Default::default()
                },
                standalone: None,
            },
        )
    };
    let variable = u32::try_from(
        legend_token_types()
            .iter()
            .position(|kind| *kind == "variable")
            .unwrap(),
    )
    .unwrap();
    let is_variable = |tokens: &SemanticTokens, image: &str, needle: &str| {
        original_db_token_is_variable(tokens, image, needle, variable)
    };
    let tokens = render(source, &analysis);
    assert!(
        is_variable(&tokens, source, "written"),
        "the exact opaque writer retains its caller argument role after reporting clear"
    );
    assert!(
        !is_variable(&tokens, source, "ordinary"),
        "the distinct opaque ordinary procedure does not borrow the writer role"
    );
    let changed = format!("{source} ");
    assert!(!is_variable(
        &render(&changed, &analysis),
        &changed,
        "written"
    ));
    let mut changed_config = analysis.clone();
    changed_config
        .body_lexer_config
        .as_mut()
        .unwrap()
        .strict_quoting ^= true;
    assert!(!is_variable(
        &render(source, &changed_config),
        source,
        "written"
    ));
    let mut missing_input = analysis;
    let call = u32::try_from(source.rfind(r"p\uD800 written").unwrap()).unwrap();
    missing_input
        .command_invocations
        .iter_mut()
        .find(|invocation| invocation.range.start() == call)
        .unwrap()
        .original_name_input = None;
    assert!(!is_variable(
        &render(source, &missing_input),
        source,
        "written"
    ));
}

#[test]
fn document_symbols_match_direct() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, SRC.to_owned(), "tcl".to_owned(), None);
    let analysis = file_analysis_incremental(&db, file, cfg(&db));
    let got = document_symbols_from_analysis(file.text(&db), &analysis);
    let profile = resolve_environment("tcl").analyser_profile();
    let analysis = Analyser::new().analyse(SRC, profile.name);
    let expected = document_symbols_from_analysis(SRC, &analysis);
    assert_eq!(got, expected);
}

#[test]
fn semantic_tokens_match_direct() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, SRC.to_owned(), "tcl".to_owned(), None);
    let got = semantic_tokens(&db, file, cfg(&db));
    let expected = standalone_tokens(SRC, "tcl", &db);
    assert_eq!(got, expected);
    assert_ne!(got.data.len(), 0);
}

/// TP: the enriched `semantic_tokens` query (backed by a
/// [`CompilationUnit`] and SSA/SCCP-derived constant-string facts) retags
/// the `.*abc` literal at its originating `set` as regex source, because
/// `regexp $my_re` provably reads that constant — see
/// [`tcl_diagnostics::regex_source`]. The cheap coarse tier
/// (standalone source structure, no `CompilationUnit`) has no
/// SSA facts to do this with, so the two streams differ — proving the
/// enrichment `semantic_tokens` performs over the coarse walk is real,
/// not a no-op: the fast-path fallback in
/// `Backend::semantic_tokens_core_data` trades this enrichment away,
/// so it must exist for the trade to mean anything.
#[test]
fn semantic_tokens_retags_constant_regex_source_true_positive() {
    crate::common::install_surfaces();
    let src = "set my_re \".*abc\"\nregexp $my_re $s\n";
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, src.to_owned(), "tcl9.0".to_owned(), None);
    let enriched = semantic_tokens(&db, file, cfg(&db));
    let coarse = standalone_tokens(src, "tcl9.0", &db);
    assert_ne!(
        enriched, coarse,
        "the CompilationUnit-informed regex-source retag must change the \
             token stream relative to the coarse (no-CU) tier"
    );
}

/// TN: a `regexp` pattern read from a variable that is *not* provably
/// constant (reassigned from a proc parameter) gets no retag from either
/// tier — the coarse and enriched streams agree, because there is no
/// constant fact for the enriched tier to add. Guards against the retag
/// firing indiscriminately on every `regexp $var` call.
#[test]
fn semantic_tokens_skips_retag_for_non_constant_pattern_true_negative() {
    crate::common::install_surfaces();
    let src = "proc match {re s} {\n    regexp $re $s\n}\n";
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, src.to_owned(), "tcl9.0".to_owned(), None);
    let enriched = semantic_tokens(&db, file, cfg(&db));
    let coarse = standalone_tokens(src, "tcl9.0", &db);
    assert_eq!(
        enriched, coarse,
        "a non-constant pattern source must not be retagged by either tier"
    );
}

/// The merged project role index must equal one built from every file's
/// procs at once — including the abstentions each file made on its own, so
/// a name one file already dropped as ambiguous is not re-adopted from
/// another file's unambiguous entry.
#[test]
fn folding_matches_direct() {
    crate::common::install_surfaces();
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, SRC.to_owned(), "tcl".to_owned(), None);
    let analysis = file_analysis_incremental(&db, file, cfg(&db));
    let got = folding_ranges_with_analysis(file.text(&db), &analysis);
    let reg = db.registry("tcl");
    let profile = resolve_environment("tcl").analyser_profile();
    let generation = static_context_for_profile(profile);
    let context = Arc::new(generation.with_command_store(reg.facts().snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        LexerConfig::for_profile(Some(profile)),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(SRC, profile.name);
    let expected = folding_ranges_with_analysis(SRC, &analysis);
    assert_eq!(got, expected);
}

#[test]
fn merged_role_index_equals_the_all_at_once_build() {
    crate::common::install_surfaces();
    let sources = [
        // `::a::grow` and `::b::grow` disagree, so this file abstains on the
        // bare `grow` key all by itself.
        "namespace eval a { proc grow {v} { upvar 1 $v x; set x 1 } }\n\
             namespace eval b { proc grow {n v} { upvar 1 $v x; set x 1 } }\n",
        // A third `grow`, unambiguous within its own file.
        "namespace eval c { proc grow {v} { upvar 1 $v x; set x 2 } }\n",
    ];
    let db = TclDatabase::default();
    let files: Vec<SourceFile> = sources
        .iter()
        .map(|s| SourceFile::new(&db, (*s).to_owned(), "tcl8.6".to_owned(), None))
        .collect();
    let project = Project::new(&db, files.clone());

    let all_procs: Vec<Arc<AnalysisResult>> = sources
        .iter()
        .map(|s| Arc::from(Analyser::new().structure_only().analyse(s, "tcl8.6")))
        .collect();
    let expected = VarNameArgRoles::from_procs(all_procs.iter().flat_map(|a| a.all_procs.values()));
    assert_eq!(*project_proc_var_index(&db, project), expected);
    // Order-independent: reversing the project's files changes nothing.
    let reversed = Project::new(&db, files.into_iter().rev().collect());
    assert_eq!(*project_proc_var_index(&db, reversed), expected);
}

#[test]
fn cross_file_object_dispatch_resolves_via_project_index() {
    crate::common::install_surfaces();
    // A class defined in one file, dispatched on via a direct constructor in
    // another: `semantic_tokens_project` resolves the method through the
    // workspace-merged `project_class_index`, so its output differs from the
    // local-only `semantic_tokens` (which leaves the method a plain string).
    let db = TclDatabase::default();
    let lib = SourceFile::new(
        &db,
        "oo::configurable create ::Pin { property node }\n".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let user = SourceFile::new(
        &db,
        "[::Pin new] configure -node 5\n".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let project = Project::new(&db, vec![lib, user]);
    let cross = semantic_tokens_project(&db, user, project, cfg(&db));
    let local = semantic_tokens(&db, user, cfg(&db));
    assert_ne!(
        cross.data, local.data,
        "cross-file index must resolve the method the local pass leaves unresolved"
    );
    // The merged index sees the class from the other file.
    assert!(
        project_class_index(&db, project)
            .classes
            .contains_key("::Pin"),
        "project index should contain ::Pin from the library file"
    );
}

#[test]
fn project_index_abstains_on_duplicate_class_name() {
    crate::common::install_surfaces();
    // The same qualified class name defined in two files is genuinely
    // ambiguous — which `::Pin` does a cross-file dispatch mean?  The merged
    // index drops it (sound-by-abstention), deterministically regardless of
    // file order, rather than letting an order-dependent "winner" leak into
    // resolution.
    let db = TclDatabase::default();
    let a = SourceFile::new(
        &db,
        "oo::class create ::Pin { method a {} {} }\n".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    let b = SourceFile::new(
        &db,
        "oo::class create ::Pin { method b {} {} }\n".to_owned(),
        "tcl9.0".to_owned(),
        None,
    );
    // Both orderings must agree (and both must drop the ambiguous class).
    for files in [vec![a, b], vec![b, a]] {
        let project = Project::new(&db, files);
        assert!(
            !project_class_index(&db, project)
                .classes
                .contains_key("::Pin"),
            "an ambiguous cross-file class name must be dropped, not resolved"
        );
    }
}
