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
//! The legend is exposed via [`legend_token_types`] and
//! [`legend_token_modifiers`] so the server advertises it in
//! the LSP `initialize` capabilities response.
//!
//! Additional variants:
//!
//! * Range variant ([`range`]) — same encoding as [`full`]
//!   filtered to tokens whose start position falls inside
//!   the request range.  Server advertises `range: true`.
//! * Delta variant — when the client's `previousResultId`
//!   matches the per-URI cached stream, the server returns the
//!   minimal token-aligned edit computed by [`diff`] (an empty
//!   edit list when nothing changed); a stale / unknown previous
//!   id falls back to a fresh full stream.
//!
//! Two **document-mode** grammars are handled here too, because neither is Tcl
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

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_compiler::analyser::{AnalysisResult, ClassHierarchy};
use tcl_compiler::compilation_unit::CompilationUnit;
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
pub use legend::{legend_custom_token_types, legend_token_modifiers, legend_token_types};
pub use object_dispatch::{NamedInstanceMap, WorkspaceTokenFacts};
use object_dispatch::{
    ObjectClassMap, insert_user_configure_options, mark_method_word, named_instances_from_analysis,
    retag_original_variable_argument,
};
#[cfg(test)]
use object_handles::static_loop_var_names;
use object_handles::{augment_loop_var_handles, augment_snit_handles};
use regex_subtokens::mark_literal_fragments;
use script_walk::{MAX_TOKEN_RECURSION, ScriptCtx, WalkFacts, collect_script};
use tcl_ide_tokens::legend;
pub use tcl_ide_tokens::{SemanticTokens, TokenEdit, diff};
pub use variable_name_roles::VarNameArgRoles;

/// Compute semantic tokens for the entire document.
#[must_use]
pub fn full(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> SemanticTokens {
    TokenHighlighter::default().full(source, dialect, registry)
}

/// First-paint semantic tokens from the written words and the registry alone.
///
/// No command is interpreted and no body is analysed, so the cost is one
/// pass over the text whatever the file's size. Command heads, subcommands,
/// options, bodies, expressions, parameters, variables and comments are
/// coloured as [`full`] colours them; what needs the analysis (user classes,
/// object dispatch, a rebound builtin, regex sources) arrives with the
/// analysed result.
#[must_use]
pub fn coarse(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> SemanticTokens {
    TokenHighlighter::default().coarse(source, dialect, registry)
}

/// [`coarse`] filtered to the tokens that start inside `range`.
#[must_use]
pub fn coarse_range(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
) -> SemanticTokens {
    TokenHighlighter::default().coarse_range(source, dialect, range, registry)
}

/// Compute semantic tokens with an optional [`CompilationUnit`] for the same
/// document.
///
/// When `cu` is `Some`, a `regexp`/`regsub` pattern supplied through a
/// provably-constant string variable (`set my_re ".*abc"; regexp $my_re $s`)
/// causes the *originating* `set` literal to be highlighted as a regex — see
/// [`tcl_compiler::regex_source`].  With `cu == None` the result is identical
/// to the pure-segmentation tokenisation (the feature is simply absent), so
/// callers without an analysis pay nothing.
#[must_use]
pub fn full_with_cu(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
) -> SemanticTokens {
    full_with_cu_and_analysis(source, dialect, registry, cu, None)
}

/// [`full_with_cu`] with an optional [`AnalysisResult`], enabling precise
/// `$obj method …` / `[dict get $objs $k] method …` highlighting against
/// *user-defined* classes (their methods and `oo::configurable` properties),
/// resolved through the analyser's class hierarchy.  `None` falls back to the
/// registry-only object-method path.
#[must_use]
pub fn full_with_cu_and_analysis(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    analysis: Option<&AnalysisResult>,
) -> SemanticTokens {
    TokenHighlighter::default().full_with_cu_and_analysis(source, dialect, registry, cu, analysis)
}

/// [`full_with_cu`] with an optional [`ClassHierarchy`] — the workspace-merged
/// project class index, so a `$obj method …` dispatch resolves against a class
/// defined in *another* file.  The salsa / server path uses this; the local
/// single-file path goes through [`full_with_cu_and_analysis`].
#[must_use]
pub fn full_with_cu_and_classes(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    classes: Option<&ClassHierarchy>,
) -> SemanticTokens {
    full_with_cu_and_classes_and_roles(source, dialect, registry, cu, classes, None)
}

/// [`full_with_cu_and_classes`] with the workspace-merged inferred variable-name
/// argument roles ([`VarNameArgRoles`]), so a `myproc arr(key) …` call whose
/// `myproc` parameter aliases a caller variable highlights its array-element
/// target like `set arr(key) …`.  The project path
/// passes a cross-file index; `None` restricts the retag to the static registry
/// roles (plus source-derived stub roles).
#[must_use]
pub fn full_with_cu_and_classes_and_roles(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    classes: Option<&ClassHierarchy>,
    proc_roles: Option<&VarNameArgRoles>,
) -> SemanticTokens {
    full_with_cu_and_facts(
        source,
        dialect,
        registry,
        cu,
        WorkspaceTokenFacts {
            classes,
            proc_roles,
            named_instances: None,
            project_classes: None,
            analysis: None,
        },
    )
}

/// [`full_with_cu_and_classes_and_roles`] with the workspace-merged named
/// bareword instance-command index bundled in, so `CLASS
/// create NAME` resolves its class exactly like the single-file
/// [`full_with_cu_and_analysis`] path does — the project token-aggregation
/// path (`semantic_tokens_project`) is the one caller with a project-wide
/// [`NamedInstanceMap`] to hand; `WorkspaceTokenFacts::default()` (every
/// other caller) skips the merge.
#[must_use]
pub fn full_with_cu_and_facts(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    facts: WorkspaceTokenFacts<'_>,
) -> SemanticTokens {
    TokenHighlighter::default().full_with_cu_and_facts(source, dialect, registry, cu, facts)
}

/// Compute semantic tokens for `range` within the document.
/// Tokens whose start position falls outside the range are
/// dropped.  Delta encoding starts from the first surviving
/// token rather than the document origin, matching the LSP
/// spec for `semanticTokens/range`.
#[must_use]
pub fn range(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
) -> SemanticTokens {
    range_with_cu(source, dialect, range, registry, None)
}

/// [`range`] with an optional [`CompilationUnit`] enabling regex-source
/// highlighting (see [`full_with_cu`]).
#[must_use]
pub fn range_with_cu(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
) -> SemanticTokens {
    range_with_cu_and_analysis(source, dialect, range, registry, cu, None)
}

/// [`range_with_cu`] with an optional [`AnalysisResult`] for user-class
/// object-method highlighting (see [`full_with_cu_and_analysis`]).
#[must_use]
pub fn range_with_cu_and_analysis(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    analysis: Option<&AnalysisResult>,
) -> SemanticTokens {
    TokenHighlighter::default()
        .range_with_cu_and_analysis(source, dialect, range, registry, cu, analysis)
}

/// [`range_with_cu`] with an optional workspace-merged [`ClassHierarchy`] (see
/// [`full_with_cu_and_classes`]).
#[must_use]
pub fn range_with_cu_and_classes(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    classes: Option<&ClassHierarchy>,
) -> SemanticTokens {
    range_with_cu_and_classes_and_roles(source, dialect, range, registry, cu, classes, None)
}

/// [`range_with_cu_and_classes`] with the workspace-merged inferred
/// variable-name argument roles (see [`full_with_cu_and_classes_and_roles`]).
#[must_use]
pub fn range_with_cu_and_classes_and_roles(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    classes: Option<&ClassHierarchy>,
    proc_roles: Option<&VarNameArgRoles>,
) -> SemanticTokens {
    range_with_cu_and_facts(
        source,
        dialect,
        range,
        registry,
        cu,
        WorkspaceTokenFacts {
            classes,
            proc_roles,
            named_instances: None,
            project_classes: None,
            analysis: None,
        },
    )
}

/// [`range_with_cu_and_classes_and_roles`] with the workspace-merged named
/// bareword instance-command index bundled in (see [`full_with_cu_and_facts`]).
#[must_use]
pub fn range_with_cu_and_facts(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: crate::definition::LspRange,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    facts: WorkspaceTokenFacts<'_>,
) -> SemanticTokens {
    TokenHighlighter::default().range_with_cu_and_facts(source, dialect, range, registry, cu, facts)
}

impl TokenHighlighter<'_> {
    /// Highlight a standalone document.
    #[must_use]
    pub fn full(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        registry: FactView<'_>,
    ) -> SemanticTokens {
        self.full_with_cu_and_analysis(source, dialect, registry, None, None)
    }

    /// Highlight a document from its source shell for first paint.
    #[must_use]
    pub fn coarse(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        registry: FactView<'_>,
    ) -> SemanticTokens {
        let shell = standalone_analyser(dialect, registry)
            .source_shell()
            .analyse(source, dialect.name);
        self.full_with_cu_and_analysis(source, dialect, registry, None, Some(&shell))
    }

    /// Highlight the requested viewport from the source shell.
    #[must_use]
    pub fn coarse_range(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        range: crate::definition::LspRange,
        registry: FactView<'_>,
    ) -> SemanticTokens {
        let shell = standalone_analyser(dialect, registry)
            .source_shell()
            .analyse(source, dialect.name);
        self.range_with_cu_and_analysis(source, dialect, range, registry, None, Some(&shell))
    }

    /// Highlight a document using its available unit and analysis.
    #[must_use]
    pub fn full_with_cu_and_analysis(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        registry: FactView<'_>,
        cu: Option<&CompilationUnit>,
        analysis: Option<&AnalysisResult>,
    ) -> SemanticTokens {
        let proc_roles = analysis.map(VarNameArgRoles::from_analysis);
        let named_instances = analysis.map(named_instances_from_analysis);
        self.full_with_cu_and_facts(
            source,
            dialect,
            registry,
            cu,
            WorkspaceTokenFacts {
                classes: analysis.map(AnalysisResult::class_hierarchy),
                proc_roles: proc_roles.as_ref(),
                named_instances: named_instances.as_ref(),
                project_classes: None,
                analysis,
            },
        )
    }

    /// Highlight a document using local and workspace facts.
    #[must_use]
    pub fn full_with_cu_and_facts(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        registry: FactView<'_>,
        cu: Option<&CompilationUnit>,
        facts: WorkspaceTokenFacts<'_>,
    ) -> SemanticTokens {
        let entries = collect_entries(source, dialect, registry, cu, facts, self);
        encode_entries(&entries)
    }

    /// Highlight the viewport using its available unit and analysis.
    #[must_use]
    pub fn range_with_cu_and_analysis(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        range: crate::definition::LspRange,
        registry: FactView<'_>,
        cu: Option<&CompilationUnit>,
        analysis: Option<&AnalysisResult>,
    ) -> SemanticTokens {
        let proc_roles = analysis.map(VarNameArgRoles::from_analysis);
        let named_instances = analysis.map(named_instances_from_analysis);
        self.range_with_cu_and_facts(
            source,
            dialect,
            range,
            registry,
            cu,
            WorkspaceTokenFacts {
                classes: analysis.map(AnalysisResult::class_hierarchy),
                proc_roles: proc_roles.as_ref(),
                named_instances: named_instances.as_ref(),
                project_classes: None,
                analysis,
            },
        )
    }

    /// Highlight the viewport using local and workspace facts.
    #[must_use]
    pub fn range_with_cu_and_facts(
        self,
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        range: crate::definition::LspRange,
        registry: FactView<'_>,
        cu: Option<&CompilationUnit>,
        facts: WorkspaceTokenFacts<'_>,
    ) -> SemanticTokens {
        let mut entries = collect_entries(source, dialect, registry, cu, facts, self);
        entries.retain(|(line, col, _, _, _)| {
            // Half-open interval per LSP `Range` semantics: start is
            // inclusive, end is exclusive.
            let pos = (*line, *col);
            let start = (range.start_line, range.start_character);
            let end = (range.end_line, range.end_character);
            pos >= start && pos < end
        });
        encode_entries(&entries)
    }
}

fn collect_entries(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    cu: Option<&CompilationUnit>,
    facts: WorkspaceTokenFacts<'_>,
    highlighter: TokenHighlighter<'_>,
) -> Vec<Entry> {
    let WorkspaceTokenFacts {
        classes,
        proc_roles,
        named_instances: _,
        project_classes,
        analysis,
    } = facts;
    let fresh_analysis;
    let analysis = if let Some(analysis) = analysis {
        analysis
    } else {
        fresh_analysis = standalone_token_analysis(source, dialect, registry);
        &fresh_analysis
    };
    let Some(current) = crate::original_context::CurrentSourceContext::capture(source, analysis)
    else {
        return Vec::new();
    };
    let config = current.config();
    let registry = current.registry();
    let dialect = current.profile();
    let generation = current.context();
    // A source shell interpreted nothing, so every command reads its written
    // words; any analysis query would interpret the document after all.
    let retained = analysis;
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

    let object_source = lexical.then_some(match facts.analysis {
        Some(analysis) => ObjectTokenSource::Analysed { analysis, unit: cu },
        None => ObjectTokenSource::Standalone,
    });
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

fn standalone_token_analysis(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> AnalysisResult {
    standalone_analyser(dialect, registry)
        .structure_only()
        .analyse(source, dialect.name)
}

fn standalone_analyser(
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> tcl_compiler::analyser::Analyser {
    let context = tcl_registry::model::context_for_profile(dialect);
    let context =
        std::sync::Arc::new(context.with_command_store(registry.snapshot().shared_registry()));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar),
    );
    tcl_compiler::analyser::Analyser::new().with_resolved_input(input)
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
