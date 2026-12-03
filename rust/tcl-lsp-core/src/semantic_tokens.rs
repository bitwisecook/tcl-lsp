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

use tcl_compiler::analyser::{AnalysisResult, ClassHierarchy};
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_ide_tokens::semantic_tokens::{self as walker, TokenAnalysis};
use tcl_registry::facts::FactView;

pub use tcl_ide_tokens::semantic_tokens::{
    NamedInstanceMap, ObjectTokenSource, TokenContributor, TokenDocument, VarNameArgRoles,
};
pub use tcl_ide_tokens::{
    SemanticTokens, TokenEdit, diff, legend_custom_token_types, legend_token_modifiers,
    legend_token_types,
};

/// The optional workspace-merged facts a semantic-tokens request can enrich
/// its object-dispatch resolution with — [`ClassHierarchy`] (cross-file
/// classes), [`VarNameArgRoles`] (cross-file proc parameter roles), and
/// [`NamedInstanceMap`] (cross-file `CLASS create NAME` bindings).
/// Bundled into one `Copy` struct so the `range_*` full-arity entry
/// point stays within budget instead of growing a ninth positional
/// parameter.
#[derive(Clone, Copy, Default)]
pub struct WorkspaceTokenFacts<'a> {
    /// The workspace-merged class hierarchy, or the local single-file one.
    pub classes: Option<&'a ClassHierarchy>,
    /// Original project class/factory/instance display cards. Present means
    /// user-class roles require this typed owner, including after refusal.
    pub project_classes: Option<
        &'a [tcl_compiler::registry_invocation::source_structure::OriginalProjectClassCards],
    >,
    /// The workspace-merged (or local) inferred proc parameter roles.
    pub proc_roles: Option<&'a VarNameArgRoles>,
    /// The workspace-merged (or local) `CLASS create NAME` bareword
    /// instance-command index.
    pub named_instances: Option<&'a NamedInstanceMap>,
    /// Local analysis, when available. Package-require floors are document
    /// facts used to resolve lifecycle-gated registry methods.
    pub analysis: Option<&'a AnalysisResult>,
}

impl<'a> WorkspaceTokenFacts<'a> {
    fn workspace(self) -> walker::WorkspaceTokenFacts<'a> {
        walker::WorkspaceTokenFacts {
            classes: self.classes,
            project_classes: self.project_classes,
            proc_roles: self.proc_roles,
            named_instances: self.named_instances,
        }
    }
}

/// Semantic token highlighter with the host's selected contributors.
#[derive(Clone, Copy, Default)]
pub struct TokenHighlighter<'a>(walker::TokenHighlighter<'a>);

impl<'a> TokenHighlighter<'a> {
    /// Use the given contributors for semantic-token requests.
    #[must_use]
    pub const fn new(contributors: &'a [&'a dyn TokenContributor]) -> Self {
        Self(walker::TokenHighlighter::new(contributors))
    }
}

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
        let named_instances = analysis.map(NamedInstanceMap::from_analysis);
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
        with_token_analysis(source, dialect, registry, facts.analysis, |analysis| {
            self.0.full(source, cu, analysis, facts.workspace())
        })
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
        let named_instances = analysis.map(NamedInstanceMap::from_analysis);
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
        with_token_analysis(source, dialect, registry, facts.analysis, |analysis| {
            self.0.range(source, range, cu, analysis, facts.workspace())
        })
    }
}

fn with_token_analysis<T>(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    analysis: Option<&AnalysisResult>,
    highlight: impl FnOnce(TokenAnalysis<'_>) -> T,
) -> T {
    match analysis {
        Some(analysis) => highlight(TokenAnalysis::Analysed(analysis)),
        None => highlight(TokenAnalysis::Standalone(&standalone_token_analysis(
            source, dialect, registry,
        ))),
    }
}

/// Acquire the standalone source structure and exact registry for token projection.
#[must_use]
pub fn standalone_token_analysis(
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
