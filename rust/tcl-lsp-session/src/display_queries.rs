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

//! Memoised projections from retained analysis to editor display.

use std::collections::HashSet;

use tcl_db::{
    AnalyserConfig, Project, SourceFile, TclDb, checked_file_token_facts_for_config,
    document_analysis_input, document_compilation_unit_for, file_analysis_incremental,
    file_token_facts, project_class_index, project_class_index_for_inputs,
    project_named_instance_index, project_named_instance_index_for_inputs, project_proc_var_index,
    project_proc_var_index_for_inputs, project_token_configuration, token_registry,
};
use tcl_ide_symbols::{document_symbols::DocumentSymbol, folding::FoldingRange};
use tcl_ide_tokens::SemanticTokens;
use tcl_ide_tokens::semantic_tokens::{
    TokenAnalysis, WorkspaceTokenFacts, standalone_token_analysis,
};

/// Document outline — wraps `document_symbols_from_analysis`, reusing the
/// tracked [`file_analysis_incremental`] so the outline shares the per-item
/// memoised analysis with the push-diagnostics path in the same edit.
// `returns(clone)`, not `returns(ref)`: the caller must be able to move the
// result out of `Cancelled::catch` and project it into `lsp-types` *outside*
// the read, because that projection has no cancellation checkpoint and a read
// held across it blocks a concurrent `set_text`. See the crate docs' "Return
// modes".
#[salsa::tracked(returns(clone))]
pub(super) fn document_symbols(
    db: &dyn TclDb,
    file: SourceFile,
    config: AnalyserConfig,
) -> Vec<DocumentSymbol> {
    let analysis = file_analysis_incremental(db, file, config);
    tcl_ide_symbols::document_symbols::document_symbols_from_analysis(file.text(db), &analysis)
}

/// Folding ranges — wraps `folding::folding_ranges`; reads the durable registry.
// `returns(clone)` for the same liveness reason as [`document_symbols`]: this
// query has no interior cancellation checkpoint at all (it is a single
// straight-line segmenter walk), so the read region must stay as short as
// possible and the projection must happen outside it.
#[salsa::tracked(returns(clone))]
pub(super) fn folding_ranges(
    db: &dyn TclDb,
    file: SourceFile,
    config: AnalyserConfig,
) -> Vec<FoldingRange> {
    let analysis = file_analysis_incremental(db, file, config);
    tcl_ide_symbols::folding::folding_ranges_with_analysis(file.text(db), &analysis)
}

/// Semantic tokens using the host highlighter and durable registry.
///
/// This query demands the document's [`tcl_unit::compilation_unit::CompilationUnit`] so a `regexp` /
/// `regsub` pattern supplied through a provably-constant string variable
/// highlights its originating `set` literal as a regex (see
/// [`tcl_diagnostics::regex_source`]), and the whole-file analysis so a
/// `$obj method …` / `[dict get $objs $k] method …` dispatch resolves against
/// user classes and their `oo::configurable` properties, not only
/// registry ones. Using the coarse, non-incremental [`tcl_db::file_analysis`] for
/// this instead of [`file_analysis_incremental`] would cost every token
/// request a *third* independent whole-file analyser walk (on top of
/// the two the diagnostics path already shares via [`tcl_db::compilation_unit`]), and
/// that walk has no interior salsa cancellation checkpoint, so a concurrent
/// edit's `set_text` would block until it finishes.  Using
/// [`file_analysis_incremental`] here instead gets the same correctness
/// (identical `AnalysisResult` shape, proven byte-identical to `file_analysis`
/// by the `per_item_corpus` gate) while sharing the diagnostics path's
/// per-item memoisation and cancellation checkpoints: a token request that
/// lands after diagnostics have already analysed this revision is a cache
/// hit, and a cold request is preemptible by the next edit instead of running
/// an uninterruptible pass to completion.
// `returns(clone)`: same liveness rule as the other bare-value queries, and the
// payload is a flat `Vec<u32>` the handler hands to the JSON-RPC layer by value
// anyway, so a borrow would buy nothing even if it were safe.
#[salsa::tracked(returns(clone))]
pub fn semantic_tokens(db: &dyn TclDb, file: SourceFile, config: AnalyserConfig) -> SemanticTokens {
    let registry = token_registry(db, file.dialect(db), config.spec_pack_key(db));
    let cu = document_compilation_unit_for(db, file, config);
    let analysis = file_analysis_incremental(db, file, config);
    // Highlighting advises: under a missing overlay it reads the plain
    // registry and drops the unavailable analysis, rather than blanking.
    let standalone;
    let token_analysis = if analysis.analysis_context_unavailable.is_none() {
        TokenAnalysis::Analysed(&analysis)
    } else {
        let profile = tcl_registry::model::ingress::profile_for_dialect(file.dialect(db));
        standalone = standalone_token_analysis(file.text(db), profile, registry.facts());
        TokenAnalysis::Standalone(&standalone)
    };
    db.token_highlighter()
        .full(file.text(db), cu.as_deref(), token_analysis)
}

/// [`semantic_tokens`] resolved against the **workspace-merged** class index, so
/// a `$obj method …` dispatch on a class defined in another project file
/// resolves too.  The server calls this when a [`Project`] is available; the
/// bare [`semantic_tokens`] (local file only) is the fallback.
///
/// This compatibility query keeps standalone cross-file indexes. Actual
/// workspace document callers use [`semantic_tokens_project_for_inputs`] and
/// the driver's per-file configuration map.
// `returns(clone)` for the same reason as [`semantic_tokens`].
#[salsa::tracked(returns(clone))]
pub fn semantic_tokens_project(
    db: &dyn TclDb,
    file: SourceFile,
    project: Project,
    config: AnalyserConfig,
) -> SemanticTokens {
    // Keep the display query subscribed to overlay changes and misses.
    let _registry = token_registry(db, file.dialect(db), config.spec_pack_key(db));
    let cu = document_compilation_unit_for(db, file, config);
    let classes = project_class_index(db, project);
    let mut seen = HashSet::new();
    let class_cards = project
        .files(db)
        .iter()
        .filter(|&&member| member != file && seen.insert(member))
        .map(|&file| file_token_facts(db, file).class_cards.clone())
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    let proc_roles = project_proc_var_index(db, project);
    let named_instances = project_named_instance_index(db, project);
    let analysis = file_analysis_incremental(db, file, config);
    if analysis.analysis_context_unavailable.is_some() {
        // A missing overlay: advise from the plain registry, as the
        // document-level query does, rather than blanking.
        return semantic_tokens(db, file, config);
    }
    db.token_highlighter().full(
        file.text(db),
        cu.as_deref(),
        TokenAnalysis::Workspace {
            facts: WorkspaceTokenFacts {
                classes: Some(&classes),
                project_classes: Some(&class_cards),
                proc_roles: Some(&proc_roles),
                named_instances: Some(&named_instances),
                analysis: Some(&analysis),
            },
            standalone: None,
        },
    )
}

/// Current document tokens with checked per-file cross-document source facts.
///
/// A missing current-file mapping returns no tokens; a missing overlay returns
/// the document-level tokens from the plain registry.
#[salsa::tracked(returns(clone))]
pub fn semantic_tokens_project_for_inputs(
    db: &dyn TclDb,
    file: SourceFile,
    project: Project,
) -> SemanticTokens {
    let Some(config) = project_token_configuration(db, project, file) else {
        return SemanticTokens::default();
    };
    let Ok(input) = document_analysis_input(db, file, config) else {
        // A missing overlay: advise from the plain registry, as the
        // document-level query does, rather than blanking.
        return semantic_tokens(db, file, config);
    };
    let cu = document_compilation_unit_for(db, file, config);
    let analysis = file_analysis_incremental(db, file, config);
    if !analysis.matches_original_source_image(
        &tcl_lexer::SourceImage::document(file.text(db)),
        input.lexer_config(),
    ) || analysis.resolved_input.as_ref() != Some(input.as_ref())
    {
        return SemanticTokens::default();
    }
    let classes = project_class_index_for_inputs(db, project);
    let mut class_providers = HashSet::new();
    let class_cards = project
        .files(db)
        .iter()
        .filter(|&&member| member != file && class_providers.insert(member))
        .map(|&member| {
            let member_config = project_token_configuration(db, project, member)?;
            checked_file_token_facts_for_config(db, member, member_config)?
                .class_cards
                .clone()
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    let proc_roles = project_proc_var_index_for_inputs(db, project);
    let named_instances = project_named_instance_index_for_inputs(db, project);
    db.token_highlighter().full(
        file.text(db),
        cu.as_deref(),
        TokenAnalysis::Workspace {
            facts: WorkspaceTokenFacts {
                classes: Some(&classes),
                project_classes: Some(&class_cards),
                proc_roles: Some(&proc_roles),
                named_instances: Some(&named_instances),
                analysis: Some(&analysis),
            },
            standalone: None,
        },
    )
}
