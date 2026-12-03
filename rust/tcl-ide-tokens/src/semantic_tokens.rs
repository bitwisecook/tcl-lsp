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

//! Tcl semantic tokens from host-supplied analysis and optional contributions.

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_ide_model::positions::LspRange;
use tcl_lexer::{LineIndex, Span};
use tcl_registry::facts::FactView;

mod original;
mod receiver_source;

mod argument_override;
mod argument_tokens;
mod command_roles;
mod command_tokens;
mod contributions;
mod emission;
mod format_subtokens;
mod object_dispatch;
mod object_handles;
pub mod projection;
mod regex_subtokens;
mod script_walk;
mod variable_name_roles;

use crate::{SemanticTokens, legend};
use argument_override::{ArgOverride, subspec_content};
#[cfg(test)]
use argument_tokens::keyword_operand_content;
use command_tokens::classify_and_push_if;
pub use contributions::{ObjectTokenSource, TokenContributor, TokenDocument, TokenHighlighter};
use emission::{
    Entry, encode_entries, end_over_terminator, push_comment_tokens, push_entered_comment_tokens,
    push_object_token, push_span_entries, push_token,
};
use legend::{MOD_DECLARATION, MOD_DEFAULT_LIBRARY, TokenKind};
pub use object_dispatch::{NamedInstanceMap, WorkspaceTokenFacts};
use object_dispatch::{
    ObjectClassMap, insert_user_configure_options, mark_method_word,
    retag_original_variable_argument,
};
#[cfg(test)]
use object_handles::static_loop_var_names;
use object_handles::{augment_loop_var_handles, augment_snit_handles};
use regex_subtokens::mark_literal_fragments;
use script_walk::{MAX_TOKEN_RECURSION, ScriptCtx, WalkFacts, collect_script};
pub use variable_name_roles::VarNameArgRoles;

/// The host's analysis for a token request.
#[derive(Clone, Copy)]
pub enum TokenAnalysis<'a> {
    /// An existing analysis for this document. Contributors use its source receipts.
    Analysed(&'a AnalysisResult),
    /// A structure-only analysis prepared for a standalone token request.
    Standalone(&'a AnalysisResult),
}

impl TokenHighlighter<'_> {
    /// Highlight the whole document from the supplied analysis and workspace facts.
    #[must_use]
    pub fn full(
        self,
        source: &str,
        cu: Option<&CompilationUnit>,
        analysis: TokenAnalysis<'_>,
        facts: WorkspaceTokenFacts<'_>,
    ) -> SemanticTokens {
        let entries = collect_entries(source, cu, analysis, facts, self);
        encode_entries(&entries)
    }

    /// Highlight tokens whose start lies inside the half-open viewport range.
    #[must_use]
    pub fn range(
        self,
        source: &str,
        range: LspRange,
        cu: Option<&CompilationUnit>,
        analysis: TokenAnalysis<'_>,
        facts: WorkspaceTokenFacts<'_>,
    ) -> SemanticTokens {
        let mut entries = collect_entries(source, cu, analysis, facts, self);
        entries.retain(|(line, col, _, _, _)| {
            let start = (range.start_line, range.start_character);
            let end = (range.end_line, range.end_character);
            (start..end).contains(&(*line, *col))
        });
        encode_entries(&entries)
    }
}

fn collect_entries(
    source: &str,
    cu: Option<&CompilationUnit>,
    input: TokenAnalysis<'_>,
    facts: WorkspaceTokenFacts<'_>,
    highlighter: TokenHighlighter<'_>,
) -> Vec<Entry> {
    let WorkspaceTokenFacts {
        classes,
        proc_roles,
        project_classes,
        ..
    } = facts;
    let (retained, object_source) = match input {
        TokenAnalysis::Analysed(analysis) => {
            (analysis, ObjectTokenSource::Analysed { analysis, unit: cu })
        }
        TokenAnalysis::Standalone(analysis) => (analysis, ObjectTokenSource::Standalone),
    };
    let Some(current) =
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, retained)
    else {
        return Vec::new();
    };
    let config = current.config();
    let registry = current.registry();
    let dialect = current.profile();
    let generation = current.context();
    // A source shell interpreted nothing, so every command reads its written
    // words; any analysis query would interpret the document after all.
    let shell = retained.is_source_shell().then_some(retained);
    let lexical = shell.is_none() && retained.allows_lexical_declaration_advice();
    let analysis = shell.is_none().then_some(retained);
    let mut entries: Vec<Entry> = Vec::new();
    let line_index = LineIndex::new(source);

    // Regex-source spans: the def-site literal words (`set my_re ".*"`) whose
    // variable flows into a `regexp`/`regsub` pattern, keyed by word start so
    // the walk can retag the matching argument.  Empty (no map lookups) when
    // there is no analysis or no such flow. The compiler decides the spans
    // under the unit's own profile, so every profile reads them.
    let regex_sources: FxHashMap<u32, Span> = cu.map_or_else(FxHashMap::default, |cu| {
        tcl_compiler::regex_source::regex_source_literal_spans(source, cu, registry, dialect)
            .into_iter()
            .map(|span| (span.start(), span))
            .collect()
    });

    let object_source = lexical.then_some(object_source);
    let Some(document) = TokenDocument::from_current(source, &current, retained, object_source)
    else {
        return Vec::new();
    };
    let declaration_heads = highlighter
        .contributors
        .iter()
        .flat_map(|contributor| contributor.declaration_heads(&document))
        .collect();

    let (object_classes, _object_collections) =
        token_object_maps(source, registry, cu, retained, lexical, facts);

    // Walk every segmented command (recursing into braced bodies, braced
    // expressions, and `[…]` command substitutions) and classify each token.
    let original_collections = cu
        .filter(|_| lexical || project_classes.is_some())
        .and_then(|unit| {
            tcl_compiler::object_types::OriginalObjectCollectionSources::capture(
                source, analysis?, unit,
            )
        });
    let original_roles = original::OriginalTokenRoles::capture(source, analysis);
    let walk = WalkFacts::new(shell, analysis);
    let ctx = ScriptCtx {
        full_source: source,
        dialect,
        config,
        context: generation.context(),
        generation: &generation,
        operand: None,
        original_words: None,
        declared_words: None,
        written_members: false,
        walk: &walk,
        lexical,
        numbers: dialect.grammar.numbers,
        registry,
        line_index: &line_index,
        // The root of a document is itself a definition body when the dialect
        // says so: a `.sslictcl` document's legal top-level words are exactly
        // its document grammar's members, painted from membership like every
        // level below. An ordinary Tcl document has no such grammar.
        oo_grammar: registry.document_grammar(),
        receiver_grammar: None,
        original_definition_parent: None,
        original_definition_members: None,
        scoped_env: None,
        regex_sources: &regex_sources,
        object_classes: &object_classes,
        classes,
        project_classes,
        analysis,
        original_collections: original_collections.as_ref(),
        original_roles: &original_roles,
        proc_roles,
        enclosing_class: None,
        declaration_heads: &declaration_heads,
        token_contributors: highlighter.contributors,
    };
    collect_context_entries(ctx, &document, &mut entries);
    entries
}

fn token_object_maps(
    source: &str,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    retained: &AnalysisResult,
    lexical: bool,
    facts: WorkspaceTokenFacts<'_>,
) -> (ObjectClassMap, ObjectClassMap) {
    let WorkspaceTokenFacts {
        classes,
        named_instances,
        project_classes,
        ..
    } = facts;
    let analysis = Some(retained);
    // Source candidates retain the same complete analysis/Module inputs as
    // their shared producer. A release profile colours handles from the unit's
    // own map; the map is display data and proves no receiver.
    let mut object_classes: ObjectClassMap = cu
        .and_then(|cu| {
            if lexical {
                tcl_compiler::object_types::logical_source_object_handle_classes(
                    cu, registry, analysis?,
                )
            } else {
                Some(tcl_compiler::object_types::object_handle_classes(
                    cu, registry,
                ))
            }
        })
        .unwrap_or_default();

    // Logical object classification shares this compatibility handle map.
    // Native source roles never recover receiver identity from its labels.
    if project_classes.is_none()
        && let Some(named) = named_instances
    {
        for (name, class) in named.compatibility_rows() {
            object_classes
                .entry(name.clone())
                .or_default()
                .insert(class.clone());
        }
    }

    // Object-*collection* → element-class map (`dict set Pins $k [Pin new]` →
    // `Pins` is a `Dict` of `Pin`), so a `[dict get $Pins $k] method …`
    // retrieval dispatch resolves the element's method.  Empty
    // without a `CompilationUnit`.
    let object_collections: ObjectClassMap = cu.map_or_else(ObjectClassMap::default, |cu| {
        tcl_compiler::object_types::object_collection_classes(cu)
    });

    // A loop that iterates an object collection binds its value variable to an
    // element, so `$v method …` in the body resolves like `[dict get $coll $k]
    // method …`.  A *syntactic* scan of the source catches every loop shape —
    // including `return [dict map {k v} $coll {…}]` / `set x [dict map …]`,
    // where the loop is nested in a command substitution and the IR never
    // surfaces it as a loop — and feeds the value variable(s) into the handle
    // map (the SpiceGenTcl `allNodes` / `actOnParam` shape).
    augment_loop_var_handles(source, retained, &object_collections, &mut object_classes);

    // snit object-handle bindings the compiler CFG doesn't surface — `install
    // NAME using TYPE` components and `set NAME [Type inst]` bare constructors —
    // via a source scan, since snit method bodies (where these live) are not
    // lowered into the CFG `object_handle_classes` reads.
    augment_snit_handles(source, retained, classes, &mut object_classes);

    (object_classes, object_collections)
}

fn collect_context_entries(
    ctx: ScriptCtx<'_>,
    document: &TokenDocument<'_>,
    entries: &mut Vec<Entry>,
) {
    let source = ctx.full_source;
    let analysis = ctx.analysis;
    let line_index = ctx.line_index;
    collect_script(ctx, source, 0, entries, 0, false);

    // The shared original source walker retains comment phase independently
    // of the semantic colours already emitted for other source roles.
    push_comment_tokens(source, line_index, analysis, entries);
    // A body the analysis did not enter is still coloured as script by the
    // walk above; its comments are read from the same regions.
    push_entered_comment_tokens(ctx, &ctx.walk.entered_scripts.borrow(), entries);

    for span in ctx
        .token_contributors
        .iter()
        .flat_map(|contributor| contributor.document_tokens(document))
    {
        push_object_token(source, line_index, span, entries);
    }

    // Sort by (line, column) so the delta encoding works.
    entries.sort_by_key(|(line, col, _, _, _)| (*line, *col));
}

#[cfg(test)]
mod tests;
