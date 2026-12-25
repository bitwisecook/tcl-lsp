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

//! Tcl source minification and translation of compacted error reports.
//!
//! Minification uses the complete retained analysis and checks that source
//! edits preserve the selected original syntax. Naming and other requested
//! passes report a typed refusal when their independent contracts are absent.

use tcl_binding::declarations::ProcDef;
use tcl_binding::signature_scan::types::SignatureCommandInvocation;
use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_model::positions::TextEdit;
use tcl_lexer::{Lexer, LexerConfig, SourceEdit, SourceMap, Span, Token, apply_edits};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;
use tcl_registry::model::ContextRegistry;

mod aliasing;
mod case_lists;
mod command_rendering;
mod expressions;
mod lexical_keywords;
mod lexical_metadata;
mod name_compaction;
mod original;
mod revisions;
mod static_folding;
mod symbol_map;
mod unminify;

use aliasing::{
    abbreviate_keywords, alias_repeated_arguments, alias_repeated_commands, alias_string_literals,
    collect_live_names, collect_symbol_shorts,
};
use command_rendering::{parse_commands, render_command};
use expressions::{shrink_expr_ast, strip_expr_whitespace_with_script_compaction};
use name_compaction::compact_names;
pub use original::{
    MinifyOptions, MinifyRefusal, MinifyTier, minify_with_analysis, minify_with_input,
};
use revisions::Revisions;
use static_folding::fold_original_static_substrings;
pub use symbol_map::{ScopedSymbolMapLabel, SymbolMap, SymbolMapReportError};
pub use unminify::{remap_line_references, unminify_error};

/// Host services for minification against the current source and its retained input.
///
/// Implementations must delegate name queries to the reference and rename
/// owners for the supplied source and analysis.
pub trait MinifyHost {
    /// Baseline profile context used to check lexical authoring compatibility.
    fn lexical_profile_context(&self, profile: &DialectProfile) -> &ContextRegistry;

    /// Analyse rewritten text with every axis of the retained input.
    fn analyse(&self, source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult;

    /// Collect applicable optimiser edits in original source coordinates.
    fn optimisation_edits(
        &self,
        source: &str,
        registry: FactView<'_>,
        profile: &'static DialectProfile,
    ) -> Vec<SourceEdit>;

    /// Ask the reference owner whether this invocation selects the procedure.
    fn invocation_references_proc(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        invocation: &SignatureCommandInvocation,
        procedure: &ProcDef,
    ) -> bool;

    /// Ask the rename owner for authenticated edits covering the selected variable.
    /// Return `None` when the owner refuses the edit.
    fn original_variable_rename_edits(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        symbol: &SignatureSourceVariableSymbol,
        new_tail: &str,
    ) -> Option<Vec<TextEdit>>;
}

/// Depth cap for [`minify_body`]'s recursion over nested control-flow
/// bodies, `[…]` command substitutions, and `expr` bodies.
/// Threaded through every function on the path back to `minify_body`
/// (`render_command`, `reconstruct_arg`/`reconstruct_raw`,
/// `minify_switch_case_list`, `minify_lambda_literal`,
/// `compress_expr`/`tokenise_expr`).
///
/// Match the formatter's recursion cap to bound stack usage in WASM hosts.
const MAX_MINIFY_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(128);

/// One argument accumulated while parsing a command.
struct Arg {
    tokens: Vec<Token>,
    is_braced: bool,
    is_quoted: bool,
}

/// Result and requested-pass refusals from minification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MinifyResult {
    /// The minified source.
    pub source: String,
    /// Compaction symbol map.
    pub symbol_map: SymbolMap,
    /// Number of retained naming or optimiser rewrites applied.
    pub optimisations_applied: usize,
    /// Length of the original source (bytes).
    pub original_length: usize,
    /// Requested transformations whose independent contracts are unavailable.
    /// Syntax compaction can succeed while a naming or insertion pass refuses.
    pub refusals: Vec<MinifyRefusal>,
}

impl MinifyResult {
    /// Length of the minified source.
    #[must_use]
    pub fn minified_length(&self) -> usize {
        self.source.len()
    }

    /// Percentage size reduction versus the original.
    #[must_use]
    pub fn savings_pct(&self) -> f64 {
        if self.original_length == 0 {
            return 0.0;
        }
        let min = f64::from(u32::try_from(self.source.len()).unwrap_or(u32::MAX));
        let orig = f64::from(u32::try_from(self.original_length).unwrap_or(u32::MAX));
        (1.0 - min / orig) * 100.0
    }
}

/// Aggressive authoring transformations, reached only after the retained
/// analysis explicitly selects lexical advice and the complete configuration
/// and availability generation match these compatibility passes. Native
/// planning never enters this path.
fn lexical_aggressive(
    source: &str,
    analysis: &AnalysisResult,
    input: &ResolvedAnalysisInput,
    isolated: bool,
    abbreviations: bool,
    host: &dyn MinifyHost,
) -> Result<MinifyResult, MinifyRefusal> {
    let dialect = input.unit_profile();
    let context = input.context_registry();
    let registry = context.commands().as_ref();
    let original_length = source.len();
    let revisions = Revisions::new(source, analysis, input, host);

    // Apply the optimiser's semantic-preserving rewrites.
    let mut opt_edits = host.optimisation_edits(source, registry.facts(), dialect);
    let opt_count = opt_edits.len();
    opt_edits.sort_by_key(|edit| (edit.span.start, edit.span.end));
    opt_edits.dedup();
    let optimised =
        apply_edits(source, &opt_edits).map_err(|_| MinifyRefusal::SourceCorrespondenceChanged)?;

    // Fold static substrings (SCCP-proven constants).
    let (folded, fold_count, static_folds) =
        fold_original_static_substrings(&optimised, input, &revisions);

    // Compact names.
    let (renamed, mut symbol_map) = compact_names(&folded, input, isolated, &revisions);
    symbol_map.static_folds = static_folds;

    // Keep observed collision candidates separate from the source/body gaps
    // that remain unresolved. This preserves the existing aggressive
    // authoring policy; it is not a completeness or absence certificate.
    let live_names = collect_live_names(&renamed, input, &revisions);
    let _unresolved_collision_debt = &live_names.gaps;
    let mut claimed_names = collect_symbol_shorts(&symbol_map);
    claimed_names.extend(live_names.names.iter().cloned());
    let (renamed, cmd_aliases) =
        alias_repeated_commands(&renamed, input, &mut claimed_names, &revisions);
    symbol_map.command_aliases = cmd_aliases;
    let (renamed, arg_aliases) =
        alias_repeated_arguments(&renamed, input, &mut claimed_names, &revisions);
    symbol_map.argument_aliases = arg_aliases;
    let (renamed, str_aliases) =
        alias_string_literals(&renamed, input, &mut claimed_names, &revisions);
    symbol_map.string_aliases = str_aliases;

    // Emit unique-prefix keyword abbreviations.
    let (renamed, abbrev_count) = if abbreviations {
        abbreviate_keywords(&renamed, input, &revisions)
    } else {
        (renamed, 0)
    };

    // Rewritten source retains the same full editing input before any further
    // script/body selection; no reporting label rebuilds its context.
    let current = revisions.analyse(&renamed);
    let minified = lexical_default(&renamed, &current)?;

    Ok(MinifyResult {
        source: minified,
        symbol_map,
        optimisations_applied: opt_count + fold_count + abbrev_count,
        original_length,
        refusals: Vec::new(),
    })
}

fn lexical_compact(
    source: &str,
    analysis: &AnalysisResult,
    input: &ResolvedAnalysisInput,
    isolated: bool,
    host: &dyn MinifyHost,
) -> Result<(String, SymbolMap), MinifyRefusal> {
    // Implementation contract: naming.minifier.lexical-authoring-passes
    // docs/design/analysis/name-resolution-proofs/minifier-lexical-authoring-passes.md
    let revisions = Revisions::new(source, analysis, input, host);
    let (renamed, symbol_map) = compact_names(source, input, isolated, &revisions);
    let current = revisions.analyse(&renamed);
    let minified = lexical_default(&renamed, &current)?;
    Ok((minified, symbol_map))
}

fn lexical_default(source: &str, analysis: &AnalysisResult) -> Result<String, MinifyRefusal> {
    // naming.minifier.retained-lexical-context
    // docs/design/analysis/name-resolution-proofs/minifier-retained-lexical-context.md
    let input = analysis
        .resolved_input
        .as_ref()
        .ok_or(MinifyRefusal::MissingAnalysisContext)?;
    let context = input.context_registry();
    let identities = analysis
        .retained_command_realm()
        .ok_or(MinifyRefusal::MissingAnalysisContext)?;
    Ok(minify_body(
        source,
        MinifyEnv {
            original_source: source,
            analysis,
            input,
            dialect: input.unit_profile(),
            config: input.lexer_config(),
            registry: context.commands().facts(),
            context: &context,
            identities,
        },
        0,
        tcl_lexer::SourceSegmentationPurpose::WholeInput,
    ))
}

/// The document-wide context every step of the minify recursion carries
/// unchanged.
///
/// Bundled rather than passed as separate parameters because the recursion is
/// deep (`minify_body` → `render_command` → `reconstruct_raw` → `minify_body`)
/// and one of its steps was already at the argument limit.
#[derive(Clone, Copy)]
struct MinifyEnv<'a> {
    /// Complete unchanged source backing every borrowed rendering region.
    original_source: &'a str,
    /// Actual analysis owning this complete source, input and Realm.
    analysis: &'a AnalysisResult,
    /// Same immutable complete driver input sealed by the retained Realm.
    input: &'a tcl_model::input::ResolvedAnalysisInput,
    /// The document's dialect, for the lexer and the abbreviation tables.
    dialect: &'static tcl_dialect::DialectProfile,
    /// Complete actual body grammar, already checked for compatibility support.
    config: LexerConfig,
    /// Actual full availability generation; no profile-default re-selection.
    context: &'a tcl_registry::model::ContextRegistry,
    /// The registry the argument roles and clause-list shapes come from.
    registry: FactView<'a>,
    /// The document's statically proven command-identity facts
    /// ([`tcl_binding::realm`]), so a body / lambda / expression /
    /// clause-list argument is recognised by the command a head *is* rather
    /// than the one it is spelled as.
    ///
    /// Read *unpositioned*: this recursion re-minifies each nested body from
    /// its own slice, segmented at offset 0, so no document-absolute offset
    /// exists at the point of the query.
    identities: &'a tcl_binding::realm::CommandBindingRealm,
}

impl MinifyEnv<'_> {
    /// Only an actual subslice of the complete held input retains coordinates.
    /// Decoded or generated text cannot recapture a source-body occurrence.
    fn original_region(self, source: &str) -> Option<Span> {
        let start =
            (source.as_ptr() as usize).checked_sub(self.original_source.as_ptr() as usize)?;
        let end = start.checked_add(source.len())?;
        (self.original_source.get(start..end)? == source).then_some(())?;
        Some(Span::new(
            u32::try_from(start).ok()?,
            u32::try_from(end).ok()?,
        ))
    }
}

/// Minify a Tcl script body (top-level or inside braces). `depth` is this
/// body's nesting level — see [`MAX_MINIFY_DEPTH`].
fn minify_body(
    source: &str,
    env: MinifyEnv<'_>,
    depth: u32,
    purpose: tcl_lexer::SourceSegmentationPurpose,
) -> String {
    let local_config = purpose.config(env.config);
    let dialect = env.dialect;
    // Native-stack safety net — see `MAX_MINIFY_DEPTH`'s doc comment.
    // Past the cap, leave this (deeply nested) body unminified rather than
    // recursing further, matching the give-up-gracefully fallback just below
    // for an unparseable body.
    if MAX_MINIFY_DEPTH.exceeded(depth) {
        return source.to_owned();
    }
    let sm = SourceMap::new(source);
    let Ok(tokens) = Lexer::with_config(source, local_config).tokenise_all() else {
        return source.to_owned();
    };

    let commands = parse_commands(source, &tokens, local_config);
    let original_words = if let Some(region) = env.original_region(source) {
        let capture = || -> Option<tcl_lexer::NativeScriptWordsPlan> {
            let image = env.identities.original_source_image()?.clone();
            if image.bytes() != env.original_source.as_bytes()
                || env.config != env.input.lexer_config()
                || !env.identities.matches_resolved_analysis_input(env.input)
                || !env
                    .identities
                    .matches_original_source_image(&image, env.config)
            {
                return None;
            }
            let plan =
                tcl_lexer::native_script_words_in_with_purpose(image, region, env.config, purpose)
                    .ok()?;
            (plan.fatal_tail.is_none() && plan.commands.len() == commands.len()).then_some(plan)
        };
        let Some(plan) = capture() else {
            return source.to_owned();
        };
        Some(plan)
    } else {
        // Deliberately decoded/generated fields have no original coordinates.
        None
    };
    if commands.is_empty() {
        return String::new();
    }

    let mut rendered: Vec<Vec<String>> = Vec::with_capacity(commands.len());
    for (index, cmd_args) in commands.iter().enumerate() {
        let original = original_words
            .as_ref()
            .and_then(|plan| plan.commands.get(index));
        let Some(command) = render_command(&sm, cmd_args, original, env, depth) else {
            return source.to_owned();
        };
        rendered.push(command);
    }

    // NB: no template deduplication here.  The former `[subst $alias]`
    // rewrite injected a `set alias {…}` preamble — a real Tcl variable
    // write that could clobber a live variable read through a
    // name-taking command (`puts [set a]`), fire traces, and change
    // `info vars` — so it is banned from this semantics-preserving tier.
    // Aggressive aliasing (an explicitly
    // behaviour-changing tier) covers the same compression ground.
    let is_irules = dialect.is_irules();
    let mut parts: Vec<String> = Vec::new();
    for arg_strs in &rendered {
        if is_irules && arg_strs.len() > 1 {
            // In iRules, `}{` is a valid word boundary — omit the
            // space between adjacent braced args to save bytes.
            let mut piece = arg_strs[0].clone();
            for w in arg_strs.windows(2) {
                let (prev, cur) = (&w[0], &w[1]);
                if prev.ends_with('}') && cur.starts_with('{') {
                    piece.push_str(cur);
                } else {
                    piece.push(' ');
                    piece.push_str(cur);
                }
            }
            parts.push(piece);
        } else {
            parts.push(arg_strs.join(" "));
        }
    }
    parts.join(";")
}

#[cfg(test)]
mod symbol_report_tests;

#[cfg(test)]
mod tests;
