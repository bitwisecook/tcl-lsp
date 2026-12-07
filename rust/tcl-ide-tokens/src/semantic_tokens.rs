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

//! Semantic-tokens provider.
//!
//! The free functions use the Tcl token walk. Hosts select additional
//! source classifications with [`TokenHighlighter`].
//!
//! Produces an LSP-encoded semantic-tokens stream covering
//! the common Tcl token categories:
//!
//! * **Keyword** — command heads carrying the registry's
//!   `LANGUAGE_KEYWORD` trait (`if`, `while`, `for`, `foreach`,
//!   `switch`, `return`, `break`, `continue`, `try`, `catch`,
//!   `proc`, `namespace`, `when`, `oo::*`, …) plus the non-command
//!   clause / `TclOO` sub-keywords (`else`, `elseif`, `method`,
//!   `constructor`, …).
//! * **Function** — every other command-head token (user
//!   procs + built-in commands).
//! * **Variable** — `$name` / `${name}` substitutions.
//! * **String** — braced literals (`{...}`) and double-quoted
//!   strings.
//! * **Number** — integer / float literals.
//! * **Comment** — `# ...` comment lines.
//! * **Namespace** — namespace-qualified names containing
//!   `::`.
//! * **Regexp** — the regex-pattern argument of `regexp` / `regsub`
//!   (registry `pattern_type == Regex`, option-skipped positional),
//!   sub-tokenised into ARE components (`RegexpGroup` /
//!   `RegexpCharClass` / `RegexpQuantifier` / `RegexpAnchor` /
//!   `RegexpEscape` / `RegexpBackref` / `RegexpAlternation`).
//! * **Event** — an iRules `when EVENT` event name.
//! * **Format** — `format` / `scan` conversion strings
//!   (`FormatPercent` / `FormatFlag` / `FormatWidth` / `FormatSpec`),
//!   `clock format` / `scan` field strings (`ClockPercent` /
//!   `ClockSpec` / `ClockModifier`), `binary format` / `scan`
//!   field strings (`BinarySpec` / `BinaryCount` / `BinaryFlag`), and
//!   `regsub` replacement backrefs (`\1` → `Number`, `\&` → `Operator`).
//! * **Object** — BIG-IP object names (pools, data groups, virtuals,
//!   nodes, …) referenced from iRules code, under the `f5-irules`
//!   dialect when its token contributor is registered.
//!
//! The legend is exposed via [`crate::legend_token_types`] and
//! [`crate::legend_token_modifiers`] so the server advertises it in
//! the LSP `initialize` capabilities response.
//!
//! Additional variants:
//!
//! * Range variant ([`TokenHighlighter::range`]) — same encoding as [`TokenHighlighter::full`]
//!   filtered to tokens whose start position falls inside
//!   the request range.  Server advertises `range: true`.
//! * Delta variant — when the client's `previousResultId`
//!   matches the per-URI cached stream, the server returns the
//!   minimal token-aligned edit computed by [`crate::diff`] (an empty
//!   edit list when nothing changed); a stale / unknown previous
//!   id falls back to a fresh full stream.
//!
//! Two **document-mode** grammars use the F5 adapter, because neither is Tcl
//! and running the Tcl tokeniser over them mis-colours the file rather than
//! merely under-colouring it (each braced block reads as one literal word, so
//! whole *lines* come out as `string`):
//!
//! * `tcl_ide_f5::config_tokens::bigip_conf_full` — BIG-IP config (`bigip.conf` / `.scf`): partition
//!   paths (`/Common/…`), IPv4 / route-domain / port literals, and the object
//!   taxonomy.  A `ltm rule { … }` stanza's body is iRules code, so it is
//!   re-walked as Tcl.
//! * `tcl_ide_f5::config_tokens::apl_full` — APL (iApp presentation).  Its `[ … ]` bracket expressions
//!   are embedded Tcl and are likewise re-walked as Tcl.
//!
//! Both lexers live in `tcl-bigip` and are non-overlapping by construction; the
//! iRules object-reference overlay (the code-relevant half of the BIG-IP
//! taxonomy) applies inside embedded rule bodies exactly as it does in a
//! standalone `.irul`.

use rustc_hash::FxHashMap;
use tcl_diagnostics::analyser::{AnalysisResult, ClassHierarchy};
use tcl_ide_model::positions::LspRange;
use tcl_lexer::{LineIndex, Span};
use tcl_registry::facts::FactView;
use tcl_unit::compilation_unit::CompilationUnit;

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
use command_tokens::classify_and_push_if;
pub use contributions::{ObjectTokenSource, TokenContributor, TokenDocument, TokenHighlighter};
use emission::{
    Entry, encode_entries, end_over_terminator, push_comment_tokens, push_entered_comment_tokens,
    push_object_token, push_span_entries, push_token,
};
use legend::{MOD_DECLARATION, MOD_DEFAULT_LIBRARY, TokenKind};
pub use object_dispatch::NamedInstanceMap;
use object_dispatch::{
    ObjectClassMap, insert_user_configure_options, mark_method_word,
    retag_original_variable_argument,
};
use object_handles::{augment_loop_var_handles, augment_snit_handles};
use regex_subtokens::mark_literal_fragments;
use script_walk::{MAX_TOKEN_RECURSION, ScriptCtx, WalkFacts, WalkState, collect_script};
pub use variable_name_roles::VarNameArgRoles;

/// Optional local or workspace facts used to classify names and object dispatch.
#[derive(Clone, Copy, Default)]
pub struct WorkspaceTokenFacts<'a> {
    /// The workspace-merged class hierarchy, or the local single-file one.
    pub classes: Option<&'a ClassHierarchy>,
    /// Original project class/factory/instance display cards. Present means
    /// user-class roles require this typed owner, including after refusal.
    pub project_classes:
        Option<&'a [tcl_binding::registry_invocation::source_structure::OriginalProjectClassCards]>,
    /// The workspace-merged (or local) inferred proc parameter roles.
    pub proc_roles: Option<&'a VarNameArgRoles>,
    /// The workspace-merged (or local) `CLASS create NAME` bareword
    /// instance-command index.
    pub named_instances: Option<&'a NamedInstanceMap>,
    /// Retained analysis for the current document, when available.
    pub analysis: Option<&'a AnalysisResult>,
}

/// The host's analysis for a token request.
#[derive(Clone, Copy)]
pub enum TokenAnalysis<'a> {
    /// Reuse the analysis and project this document's class and procedure facts.
    Analysed(&'a AnalysisResult),
    /// A structure-only analysis prepared for a standalone token request.
    Standalone(&'a AnalysisResult),
    /// Classify with the supplied workspace facts and their retained analysis.
    Workspace {
        /// The workspace's chosen facts for the current document.
        facts: WorkspaceTokenFacts<'a>,
        /// Source structure supplied by the host when no retained analysis is available.
        standalone: Option<&'a AnalysisResult>,
    },
}

impl TokenHighlighter<'_> {
    /// Highlight the whole document from the supplied analysis and workspace facts.
    #[must_use]
    pub fn full(
        self,
        source: &str,
        cu: Option<&CompilationUnit>,
        analysis: TokenAnalysis<'_>,
    ) -> SemanticTokens {
        let entries = collect_entries(source, cu, analysis, self);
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
    ) -> SemanticTokens {
        let mut entries = collect_entries(source, cu, analysis, self);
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
    highlighter: TokenHighlighter<'_>,
) -> Vec<Entry> {
    match input {
        TokenAnalysis::Analysed(analysis) => {
            let proc_roles = VarNameArgRoles::from_analysis(analysis);
            let named_instances = NamedInstanceMap::from_analysis(analysis);
            collect_with_facts(
                source,
                cu,
                analysis,
                ObjectTokenSource::Analysed { analysis, unit: cu },
                WorkspaceTokenFacts {
                    classes: Some(analysis.class_hierarchy()),
                    proc_roles: Some(&proc_roles),
                    named_instances: Some(&named_instances),
                    ..WorkspaceTokenFacts::default()
                },
                highlighter,
            )
        }
        TokenAnalysis::Standalone(analysis) => collect_with_facts(
            source,
            cu,
            analysis,
            ObjectTokenSource::Standalone,
            WorkspaceTokenFacts::default(),
            highlighter,
        ),
        TokenAnalysis::Workspace { facts, standalone } => {
            let (analysis, object_source) = if let Some(analysis) = facts.analysis {
                (analysis, ObjectTokenSource::Analysed { analysis, unit: cu })
            } else {
                let Some(analysis) = standalone else {
                    return Vec::new();
                };
                (analysis, ObjectTokenSource::Standalone)
            };
            collect_with_facts(source, cu, analysis, object_source, facts, highlighter)
        }
    }
}

fn collect_with_facts(
    source: &str,
    cu: Option<&CompilationUnit>,
    retained: &AnalysisResult,
    object_source: ObjectTokenSource<'_>,
    facts: WorkspaceTokenFacts<'_>,
    highlighter: TokenHighlighter<'_>,
) -> Vec<Entry> {
    let WorkspaceTokenFacts {
        classes,
        proc_roles,
        project_classes,
        ..
    } = facts;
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
        tcl_diagnostics::regex_source::regex_source_literal_spans(source, cu, registry, dialect)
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
            tcl_unit::object_types::OriginalObjectCollectionSources::capture(
                source, analysis?, unit,
            )
        });
    let original_roles = original::OriginalTokenRoles::capture(source, analysis);
    let walk = WalkFacts::new(shell, analysis, declaration_heads, highlighter.contributors);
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
                tcl_unit::object_types::logical_source_object_handle_classes(
                    cu, registry, analysis?,
                )
            } else {
                Some(tcl_unit::object_types::object_handle_classes(cu, registry))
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
        tcl_unit::object_types::object_collection_classes(cu)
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
    let entered_scripts = {
        let mut state = WalkState::new(entries);
        collect_script(ctx, source, 0, &mut state, 0, false);
        state.entered_scripts
    };

    // The shared original source walker retains comment phase independently
    // of the semantic colours already emitted for other source roles.
    push_comment_tokens(source, line_index, analysis, entries);
    // A body the analysis did not enter is still coloured as script by the
    // walk above; its comments are read from the same regions.
    push_entered_comment_tokens(ctx, &entered_scripts, entries);

    for span in ctx
        .walk
        .token_contributors
        .iter()
        .flat_map(|contributor| contributor.document_tokens(document))
    {
        push_object_token(source, line_index, span, entries);
    }

    // Sort by (line, column) so the delta encoding works.
    entries.sort_by_key(|(line, col, _, _, _)| (*line, *col));
}

/// Acquire source structure using the supplied profile and exact command store.
///
/// Also used for embedded Tcl in configuration documents, which has no
/// retained database analysis.
#[must_use]
pub fn standalone_token_analysis(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: tcl_registry::facts::FactView<'_>,
) -> AnalysisResult {
    let context = tcl_registry::model::context_for_profile(profile);
    let context =
        std::sync::Arc::new(context.with_command_store(registry.snapshot().shared_registry()));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input)
        .structure_only()
        .analyse(source, profile.name)
}
