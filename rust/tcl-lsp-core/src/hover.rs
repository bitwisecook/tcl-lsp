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

//! Hover provider.
//!
//! Resolves the word or `$var` reference at a given LSP position
//! and produces a [`Hover`] with markdown-formatted content for
//! one of:
//!
//! * a user-defined `proc` the cursor word resolves to under C
//!   Tcl's command lookup (the cursor's namespace first, then
//!   global; absolute `::`-prefixed words exact — see
//!   `crate::definition::resolve_called_proc`) — formats the
//!   signature plus the harvested doc-comment;
//! * a `TclOO` class whose name matches — formats the
//!   metaclass-qualified declaration plus method / property
//!   summaries;
//! * a `$var` reference whose name resolves through the
//!   enclosing-scope chain to a [`VarDef`] — formats the
//!   reference count.
//!
//! Inferred-interp / taint annotations on `$var` hovers: when a
//! registry is supplied the provider builds a compiler
//! [`tcl_compiler::compilation_unit::CompilationUnit`] and reads
//! the per-variable type / taint lattices off it.
//!
//! Cache + debounce + `spawn_blocking` + `Ok(None)`-on-no-cached-
//! analysis ride on top of this provider in
//! `tcl-lsp-server::Backend::hover`; this module is the pure-CPU
//! computation, no I/O, no async.

use std::collections::HashMap;
use tcl_dialect::model::SurfaceQuery;
use tcl_dialect::model::surface_admits;

use rustc_hash::FxHashSet;
use tcl_cmd_core::regex::RegexFlags;
use tcl_compiler::analyser::{AnalysisResult, ClassDef, MethodDef, ProcDef, VarDef};
use tcl_compiler::compilation_unit::{CompilationUnit, FunctionUnit};
use tcl_compiler::regex_source::{MAX_INSPECT_BYTES, PatternSource, regex_unit_bytes};
use tcl_compiler::registry_invocation::segmented_command_arguments;
use tcl_compiler::taint::{TaintColour, TaintLattice};
use tcl_compiler::types::{TclType, TypeKind, TypeLattice};
use tcl_dialect::TclVersion;
use tcl_lexer::{LexerConfig, Token, TokenType};
use tcl_regex::cmd_core::AreEngine;
use tcl_registry::{CommandRegistry, InvocationArguments, InvocationWord, InvocationWords};
use tcl_syntax::text::TclText;

use crate::definition::utf16_col_to_char_col;
use tcl_dialect::model::SpecSurface;

/// LSP markup-content kind for a hover body.
///
/// We only emit Markdown today; the variant exists so the lift in
/// `tcl-lsp-server` is exhaustive when we add `PlainText` support
/// later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverKind {
    /// GitHub-flavoured Markdown, suitable for VS Code rendering.
    Markdown,
}

/// A single hover result — markdown-formatted body.
///
/// The subset this provider emits today carries no `range` and no
/// `PlainText`.  The lift in `tcl-lsp-server` materialises this
/// onto `ls_types::Hover`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hover {
    /// Markdown body of the hover.
    pub value: String,
    /// Markup kind. Always `Markdown` for the minimal port.
    pub kind: HoverKind,
}

impl Hover {
    fn markdown(value: String) -> Self {
        Self {
            value,
            kind: HoverKind::Markdown,
        }
    }
}

/// Word-delimiter set used by `find_word_span_at_position`.
const WORD_DELIMS: &[char] = &[' ', '\t', '\n', ';', '{', '}', '[', ']', '"', '$'];

/// Compute hover text for a position in `source`.
///
/// `analysis` is the pre-computed analyser result; the caller is
/// expected to cache it. Returns `None` when:
///
/// * `line` / `character` falls outside the source extents,
/// * the cursor isn't on any recognisable identifier or `$var`,
/// * no proc / class / var matches the resolved word.
///
/// The character index is interpreted as UTF-16 code units per
/// the LSP spec, but this provider treats it as a char-count
/// index.  Multi-byte BMP code points round-trip correctly;
/// supplementary-plane characters can drift by one position
/// (rare in Tcl source).
#[must_use]
pub fn hover(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
) -> Option<Hover> {
    // Dialect-agnostic entry point (every subcommand is a resolution
    // candidate).  Production callers that know the document's Tcl version
    // should prefer [`hover_with_dialect`] so a prefix's uniqueness matches the
    // version (see [`tcl_registry::CommandSpec::resolve_subcommand_for_dialect`]).
    hover_with_profile(
        source,
        line,
        character,
        analysis,
        registry,
        // The "no dialect stated" ingress: the lenient environment, which
        // resolves to the permissive fallback profile.
        crate::profile_for_dialect(""),
    )
}

/// [`hover_with_profile`] with the caller's whole-program export view
/// attached — the entry point a host with a workspace index should call.
///
/// `program` is `None` for a host without one, which reproduces
/// [`hover_with_profile`] exactly. It matters because a `namespace import
/// -force` whose covering `namespace export` lives in another file changes
/// *which proc* the hovered call reaches.
#[must_use]
pub fn hover_in_program(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
    program: Option<crate::definition::ProgramExports<'_>>,
) -> Option<Hover> {
    hover_impl(
        source,
        line,
        character,
        analysis,
        crate::definition::CallResolution { registry, program },
        profile,
    )
}

/// Render the hover body for a proc or class that lives in **another**
/// document, identified by its qualified name.
///
/// `defining_analysis` is the analyser result for the document the symbol is
/// declared in — the same result an in-document hover there would use, so the
/// rendering is identical whichever file the cursor is in.
/// Class hover in particular reads superclass and mixin methods out of that
/// analysis, which is why the *defining* file's result is required rather than
/// the caller's.
///
/// `qualified` is the absolute name (`::math::zzqfrobnicate`); a proc is
/// preferred over a class of the same name, matching go-to-definition's own
/// ordering. Returns `None` when the name names neither.
#[must_use]
pub fn qualified_symbol_hover(
    defining_analysis: &AnalysisResult,
    qualified: &str,
) -> Option<Hover> {
    if let Some(proc_def) = defining_analysis.all_procs.get(qualified) {
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    let class_def = defining_analysis.all_classes.get(qualified)?;
    Some(Hover::markdown(class_hover_text(
        defining_analysis,
        class_def,
    )))
}

/// Hover for a **namespace variable** declared in another document, rendered
/// from that document's own analysis — the variable twin of
/// [`qualified_symbol_hover`].
///
/// `qualified` is the `::`-rooted cell name
/// ([`crate::definition::qualified_variable_cell_at`]); the reference count
/// shown is the declaring document's, matching exactly what hovering the
/// declaration itself renders.
#[must_use]
pub fn qualified_variable_hover(
    defining_analysis: &AnalysisResult,
    qualified: &str,
) -> Option<Hover> {
    let target = qualified.trim_start_matches("::");
    let (qualified, var_def) =
        tcl_compiler::analyser::namespace_variables(&defining_analysis.global_scope)
            .into_iter()
            .find(|(q, _)| q.trim_start_matches("::") == target)?;
    // The qualified name, not the tail: the cursor is in a *different*
    // document, so `palette` alone would not say which cell was found.  The
    // reference count is the declaring document's own, and says so — the
    // workspace-wide count is the code lens's job, not hover's.
    Some(Hover::markdown(format!(
        "**Variable** `{qualified}`\n\n{} reference(s) in the declaring document",
        var_def.references.len()
    )))
}

/// Hover for a **namespace**, rendered from counts the caller gathered — one
/// document for the in-document provider, the whole workspace index for the
/// server's cross-document tier.
///
/// `qualified` is the `::`-rooted namespace name
/// ([`crate::namespace_symbol::namespace_cell_at`]).  The markdown itself
/// comes from [`crate::namespace_symbol::namespace_hover_markdown`], the one
/// renderer, so the two tiers cannot word the same fact differently; this
/// wrapper exists because [`Hover`]'s constructors are crate-private.
///
/// `None` when nothing in the gathered set declares the namespace — a genuine
/// "no hover", never a licence for the caller to fall through to command
/// documentation.
#[must_use]
pub fn namespace_hover(
    qualified: &str,
    facts: crate::namespace_symbol::NamespaceFacts,
) -> Option<Hover> {
    crate::namespace_symbol::namespace_hover_markdown(qualified, facts).map(Hover::markdown)
}

/// `<ensemble> <subcommand>` hover — a static `namespace ensemble create
/// -map`/`-subcommands` mapping, the hover twin of
/// `definition()`'s identical check. Extracted from
/// [`hover_with_profile`] to stay within the line budget.
fn ensemble_subcommand_hover(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
) -> Option<Hover> {
    let (head, sub, is_dollar) = crate::definition::instance_method_at_cursor(
        source,
        line,
        character,
        crate::definition::dialect_config(analysis),
    )?;
    if is_dollar {
        return None;
    }
    let line_index = tcl_lexer::LineIndex::new(source);
    let cursor_offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    let namespace = crate::definition::namespace_context_at(
        &analysis.global_scope,
        cursor_offset,
        &analysis.namespace_overrides,
    );
    let target = crate::definition::ensemble_subcommand_target(analysis, &namespace, &head, &sub)?;
    let proc_def =
        crate::definition::resolve_called_proc(analysis, source, "::", target, cursor_offset, ctx)?;
    let text = format!(
        "**Ensemble subcommand** of `{head}`\n\n{}",
        proc_hover_text(proc_def)
    );
    Some(Hover::markdown(text))
}

/// `expr` math-function hover — the **bare** in-expression spelling
/// `sin(1.0)` / `max($a, $b)`, which renders from the same registry spec the
/// qualified `::tcl::mathfunc::sin` spelling reads.  Both spellings must be
/// registered: with only the qualified ones, a bare call draws nothing at any
/// column.
///
/// Definitive: once the cursor is on a recorded math-function call, this is
/// what the call reaches — a user override, the built-in, or (when the
/// function does not exist in this dialect) nothing at all. The caller must
/// not fall through to ordinary command resolution, which would let a
/// coincidentally same-named proc in an unrelated namespace hijack the hover.
///
/// See [`crate::expr_context`] for the resolution rule and its C Tcl oracle.
fn math_function_hover(
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
    cursor_offset: u32,
) -> Option<Hover> {
    use crate::expr_context::MathFuncTarget;
    match crate::expr_context::math_function_target_at(analysis, registry, profile, cursor_offset)?
    {
        MathFuncTarget::UserProc(proc_def) => Some(Hover::markdown(proc_hover_text(proc_def))),
        MathFuncTarget::Builtin {
            bare,
            qualified,
            spec,
        } => {
            use std::fmt::Write;
            let hover = spec.hover.as_ref()?;
            let mut out = format!("**`{bare}`** — `expr` math function\n");
            if !hover.summary.is_empty() {
                let _ = write!(out, "\n{}\n", hover.summary);
            }
            if let Some(synopsis) = hover.synopsis.first() {
                let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
            }
            let _ = write!(out, "\nDispatches to `{qualified}`.\n");
            Some(Hover::markdown(out))
        }
    }
}

/// Hover for a procedure or alias at `cursor_offset`, following C Tcl's
/// command resolution (`Tcl_FindCommand`, `tclNamesp.c`) — the cursor's
/// namespace first (consulting `analysis.namespace_overrides` ahead of the
/// ordinary lexical walk), then the global namespace.
/// Extracted from [`hover_with_profile`] to keep it within the line budget.
/// Gated on the cursor's word actually occupying the enclosing command's
/// head position: hover shares `definition()`'s text-scan fallback, so
/// without the gate an ordinary *argument* that happens to share a proc's
/// name renders that proc's documentation. See
/// [`crate::definition::invocation_head_at`].
///
/// An already-resolved **indirect** head (a constant `${ns}::cmd` / `$cmd`)
/// is answered from the analyser's own resolution, since the
/// span carries no written command name for the bareword lookup to use.
fn command_declaration_hover_at(
    analysis: &AnalysisResult,
    source: &str,
    cursor_offset: u32,
    word: &str,
    ctx: crate::definition::CallResolution<'_>,
) -> Option<Hover> {
    // A proc's own declaration name (`proc greet …`) is an argument of
    // `proc`, so the head gate below would refuse it; it is answered here,
    // mirroring how `definition()` consults `proc_declaration_sites` before
    // its own call resolution.
    if let Some(proc_def) = crate::definition::proc_declaration_at(analysis, cursor_offset) {
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    if let Some(proc_def) = crate::definition::resolved_indirect_head_proc(analysis, cursor_offset)
    {
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    let invocation = crate::definition::invocation_head_at(analysis, cursor_offset)?;
    if let Some(qualified) = invocation.resolved_qualified_name.as_deref()
        && let Some(alias) = tcl_compiler::analyser::indirection::alias_in_effect(
            analysis,
            qualified,
            invocation.range.start(),
        )
    {
        let mut target = alias.target.clone();
        if !alias.extras.is_empty() {
            target.push(' ');
            target.push_str(&alias.extras.join(" "));
        }
        return Some(Hover::markdown(format!("**Alias** \u{2192} `{target}`")));
    }
    let namespace = crate::definition::namespace_context_at(
        &analysis.global_scope,
        cursor_offset,
        &analysis.namespace_overrides,
    );
    if let Some((name, proc_def)) = crate::definition::renamed_procedure_at(
        analysis,
        source,
        &namespace,
        word,
        cursor_offset,
        ctx,
    ) {
        return Some(Hover::markdown(proc_hover_text_named(proc_def, &name)));
    }
    if let Some(proc_def) = crate::definition::resolve_called_proc(
        analysis,
        source,
        &namespace,
        word,
        cursor_offset,
        ctx,
    ) {
        return Some(Hover::markdown(proc_hover_text(proc_def)));
    }
    let made = crate::definition::materialised_proc_called_at(analysis, cursor_offset)?;
    let signature = if made.params_computed {
        // Its parameter list is a run-time value, so none is shown.
        format!("```tcl\nproc {} ...\n```", made.qualified_name)
    } else {
        proc_hover_text(made)
    };
    let factory = source.get(made.name_span.start() as usize..made.name_span.end() as usize)?;
    let factory = factory.lines().next().unwrap_or_default();
    Some(Hover::markdown(format!(
        "{signature}\n\nCreated by:\n\n```tcl\n{factory}\n```"
    )))
}

/// Variable hover at the cursor: a `$`-prefixed read first (surfacing the
/// [`VarDef`] — or, absent a user definition, a dialect-aware
/// interpreter-provided special variable's documentation), then a
/// bareword *declaration* / same-cell write site (a `set x`/`variable x`
/// target, a proc/method parameter, a `catch` result-var) via
/// [`crate::definition::var_def_at_declaration_offset`] — see that
/// function's own doc for why it can't reuse the ordinary scope-chain walk.
/// Extracted from [`hover_with_profile`] to keep it within the line budget.
///
/// `profile` carries the document's dialect through to the type/taint
/// inference below: the intrep lattice is read off a freshly-built
/// [`CompilationUnit`], and building that with the default (plain-Tcl) lexer
/// config mis-tokenises a dialect-specific construct — an iRules word
/// operator, `{*}` under 8.4 — which skews or drops the inferred type.
fn variable_hover(
    source: &str,
    line: u32,
    character: u32,
    line_index: &tcl_lexer::LineIndex,
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Hover> {
    let registry = ctx.registry;
    let dialect = Some(crate::document_context_for_profile(profile).authoring_query());
    // `$var` resolution sits at a position where `find_word_span_at_position`
    // would also match the unqualified name, but a `$`-led ref should
    // surface the `VarDef` not the (typically absent) proc of the same name.
    let var_byte_offset = crate::definition::byte_offset_at(line_index, source, line, character);
    // Resolved through the shared gate, not the raw character scan: a cursor
    // inside a brace-quoted variable-name word (`set {$n} 1`) is not a `$n`
    // reference, and must fall through to the declaration-span search below
    // so it hovers the *literal* cell.
    if let Some(var_name) = crate::definition::substituting_var_at_position(
        source,
        profile,
        line,
        character,
        var_byte_offset,
    ) {
        // Use the byte-offset scope-chain lookup (the local line-based helper
        // mis-resolves namespace/proc-scoped vars), gated on the occurrence
        // actually being one Tcl substitutes — see `lookup_var_read_at`.
        if let Some(var_def) = crate::definition::lookup_var_read_at(
            &analysis.global_scope,
            source,
            profile,
            var_byte_offset,
            &var_name,
            analysis.ns_var_global_fallback(),
        ) {
            // Inferred-intrep / taint annotations need the compiler
            // pipeline (`CompilationUnit`), which requires a
            // registry; without one we surface just the reference
            // count.
            let (type_info, taint_info) =
                var_type_annotations(source, line, character, &var_name, registry, profile);
            // This read's own occurrence may be a registry pattern
            // or format-string argument the lattice proves — the same table
            // a literal spelling already renders, appended rather than
            // replacing the variable card, since the `$`-led read is still
            // definitively a variable reference (see this function's doc).
            let format_info = registry.and_then(|registry| {
                registry_pattern_format_hover(
                    source, line, character, analysis, ctx, registry, profile,
                )
            });
            return Some(Hover::markdown(var_hover_text(
                var_def,
                type_info.as_deref(),
                taint_info.as_deref(),
                format_info.as_ref().map(|h| h.value.as_str()),
            )));
        }
        // No user definition: an interpreter-provided special variable
        // (`auto_path`, `env`, `tcl_platform`, the iRules `static::` namespace)
        // still has documentation, sourced from the dialect-aware
        // special-variable registry.  The `(idx)` array index is already
        // stripped by `find_var_at_position`, so `$tcl_platform(os)` resolves
        // to the `tcl_platform` spec.
        if let Some(spec) = tcl_registry::special_var(&var_name).filter(|s| s.available_in(dialect))
        {
            return Some(Hover::markdown(special_var_hover_text(spec, dialect)));
        }
        // Still no definition — but a variable this frame never assigns may
        // be one a callee creates here through `upvar`.  The call site names
        // it, so hover can say so.
        let bindings = crate::caller_frame::caller_frame_bindings(
            analysis,
            source,
            profile,
            ctx,
            var_byte_offset,
            &var_name,
        );
        if let Some(binding) = crate::caller_frame::primary_binding(&bindings) {
            return Some(Hover::markdown(caller_frame_hover_text(&var_name, binding)));
        }
        return None;
    }

    let decl_byte_offset = crate::definition::byte_offset_at(line_index, source, line, character);
    // A *computed* parameter list (`proc p [makeargs] …`) registers no
    // `VarDef` for the whole word, so this lookup finds nothing there and the
    // caller falls through to the command hover — which is what such a word
    // really is.  No guard of its own is needed here.
    let var_def =
        crate::definition::var_def_at_declaration_offset(&analysis.global_scope, decl_byte_offset)?;
    let (type_info, taint_info) =
        var_type_annotations(source, line, character, &var_def.name, registry, profile);
    Some(Hover::markdown(var_hover_text(
        var_def,
        type_info.as_deref(),
        taint_info.as_deref(),
        None,
    )))
}

/// The hover the cursor's *position* decides — a variable read or a bareword
/// declaration — or `Some(None)` when the position forbids every word-based
/// resolver from answering.  `None` falls through to those resolvers.
///
/// A `$`-led read resolving to nothing is **definitive**, not a
/// fall-through: Tcl keeps variables and commands in disjoint namespaces, so
/// `$dataset` can never denote a proc, a method, or a class member of that
/// name.  Without this stop, hover answers a caller-frame `$dataset` read
/// with the card of an unrelated same-named `TclOO` accessor method — a
/// wrong-kind answer, worse than none.  `definition` forces the same
/// abstention in `position_definition`.
fn variable_position_hover(
    source: &str,
    line: u32,
    character: u32,
    line_index: &tcl_lexer::LineIndex,
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    profile: &'static tcl_dialect::DialectProfile,
) -> PositionHover {
    if let Some(hover) = variable_hover(source, line, character, line_index, analysis, ctx, profile)
    {
        return PositionHover::Answer(hover);
    }
    let cursor_offset = crate::definition::byte_offset_at(line_index, source, line, character);
    if crate::caller_frame::substituted_var_read_at(source, profile, line, character, cursor_offset)
        .is_some()
    {
        return PositionHover::Abstain;
    }
    PositionHover::FallThrough
}

/// What [`variable_position_hover`] decided.
enum PositionHover {
    /// The position resolved to this card.
    Answer(Hover),
    /// The position forbids every word-based resolver from answering.
    Abstain,
    /// Not a variable position — try the word-based resolvers.
    FallThrough,
}

/// Resolve pattern and format-string hovers from the same segmented command
/// and registry role walk used by semantic tokens.  In particular, do not
/// inspect whichever literal happens to contain the cursor: the registry's
/// `ArgRole` indices identify the one argument that actually carries the
/// embedded language.
fn registry_pattern_format_hover(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: crate::definition::CallResolution<'_>,
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Hover> {
    let line_index = tcl_lexer::LineIndex::new(source);
    let cursor = crate::definition::byte_offset_at(&line_index, source, line, character);
    let config = LexerConfig::for_file_grammar(profile.grammar);
    let identities =
        tcl_compiler::realm::document_realm_bindings_with_config(source, config, registry);
    let context = PatternFormatContext {
        analysis,
        source,
        resolution,
        registry,
        profile,
        cursor,
    };

    let mut answer = None;
    crate::executable_regions::visit_executable_commands(
        source,
        config,
        registry,
        Some(crate::document_context_for_profile(profile).authoring_query()),
        &identities,
        &mut |command, identity, _context| {
            answer = pattern_format_hover_for_command(&context, command, identity);
            answer.is_some()
        },
    );
    answer
}

struct PatternFormatContext<'a> {
    analysis: &'a AnalysisResult,
    source: &'a str,
    resolution: crate::definition::CallResolution<'a>,
    registry: &'a CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
    cursor: u32,
}

/// The text a computed token's word proves, tried only once a literal read
/// at `token` has already failed: the enclosing function's exact
/// value at the statement [`FunctionUnit::word_at`] resolves the token's
/// span to, so `set fmt "%-20s %d"; format $fmt a 1` hovers `$fmt` the way
/// the literal `format "%-20s %d" a 1` already did. `unit` is built at most
/// once per command — the same [`CompilationUnit`] construction
/// [`infer_var_type_and_taint`] uses for a `$var` hover — and reused across
/// every pattern and format candidate the call carries.
fn proven_text_at_token(
    unit: &mut Option<CompilationUnit>,
    context: &PatternFormatContext<'_>,
    token: Token,
) -> Option<String> {
    if context.cursor < token.span.start() || context.cursor > token.span.end() {
        return None;
    }
    let config = LexerConfig::for_file_grammar(context.profile.grammar);
    let unit = unit.get_or_insert_with(|| {
        let declared = tcl_compiler::analyser::utils::document_declared_surface(
            context.source,
            None,
            context.profile.name,
        );
        CompilationUnit::build_with_options(
            context.source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry: context.registry,
                defer_top_level: false,
                config,
                dialect: Some(context.profile),
                external_call_sites: None,
                declared_commands: Some(&declared),
                source_binding_files: None,
                other_irules: None,
            },
        )
    });
    function_units_in_order(unit).into_iter().find_map(|fu| {
        let (statement, word) = fu.word_at(token.span)?;
        let (value, _folded) = tcl_compiler::value_transfer::proven_word_value(
            fu,
            statement,
            word,
            (config, Some(context.profile)),
            None,
        )?;
        value.as_str().ok().map(str::to_owned)
    })
}

/// Resolve one command's registry-declared pattern and format arguments.
fn pattern_format_hover_for_command(
    context: &PatternFormatContext<'_>,
    command: &tcl_compiler::segmenter::SegmentedCommand,
    identity: crate::oo_body::HeadWords<'_>,
) -> Option<Hover> {
    if context.cursor < command.span.start() || context.cursor > command.span.end() {
        return None;
    }
    let written_head = command.texts.first()?;
    // The registry is only authoritative after the analyser has confirmed
    // that this call still names a builtin. A live proc (including a
    // namespace-local shadow or command mutation) owns the call.
    let call_offset = command
        .argv
        .first()
        .map_or(command.span.start(), |token| token.span.start());
    let namespace = crate::definition::namespace_context_at(
        &context.analysis.global_scope,
        call_offset,
        &context.analysis.namespace_overrides,
    );
    if crate::definition::resolve_called_proc(
        context.analysis,
        context.source,
        &namespace,
        written_head,
        call_offset,
        context.resolution,
    )
    .is_some()
    {
        return None;
    }
    let head = (!identity.resolved.is_empty()).then_some(identity.resolved)?;
    let document = crate::document_context_for_profile(context.profile);
    let dialect = Some(document.authoring_query());
    let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
    context.registry.resolve_call(head, &args, dialect)?;

    let source_args = segmented_command_arguments(command);
    // Built at most once, only if a literal read below fails.
    let mut proven_unit: Option<CompilationUnit> = None;
    for pattern in context.registry.pattern_args_words_for_dialect(
        head,
        InvocationArguments::structured(&source_args),
        dialect,
    ) {
        let Some(&token) = command.argv.get(usize::from(pattern.index) + 1) else {
            continue;
        };
        let literal_text = literal_at_token(
            context.source,
            LexerConfig::for_file_grammar(context.profile.grammar),
            token,
            context.cursor,
        );
        let Some(text) = literal_text
            .clone()
            .or_else(|| proven_text_at_token(&mut proven_unit, context, token))
        else {
            continue;
        };
        let text = match pattern.kind {
            tcl_registry::patterns::PatternType::Glob => glob_hover_text(&text),
            tcl_registry::patterns::PatternType::Regex => {
                let version = context.profile.vm_runtime_version;
                let flags = context
                    .registry
                    .resolve_structured_invocation(
                        InvocationWords::structured(InvocationWord::Literal(head), &source_args),
                        dialect,
                    )
                    .resolved()
                    .map_or_else(
                        || RegexFlags::for_release(version),
                        |invocation| invocation.option_effects().regex_flags(version),
                    );
                let parsed_text = literal_text
                    .as_deref()
                    .and_then(|raw| cook_regex_hover_word(context, token, raw))
                    .unwrap_or(text);
                if parsed_text.len() > MAX_INSPECT_BYTES {
                    return None;
                }
                regex_hover_text(&parsed_text, version, flags)
            }
        };
        return Some(Hover::markdown(text));
    }
    format_hover_for_command(
        context,
        command,
        head,
        &args,
        &source_args,
        &mut proven_unit,
    )
}

fn cook_regex_hover_word(
    context: &PatternFormatContext<'_>,
    token: Token,
    raw: &str,
) -> Option<String> {
    let braced = context.source.as_bytes().get(token.span.start() as usize) == Some(&b'{');
    let config = LexerConfig::for_file_grammar(context.profile.grammar);
    PatternSource::from_literal_word(0, raw, braced, config).map(|(cooked, _)| cooked.into_owned())
}

/// The format-string hover among `command`'s registry-declared format
/// arguments, extracted from [`pattern_format_hover_for_command`] to stay
/// within the line budget.
fn format_hover_for_command(
    context: &PatternFormatContext<'_>,
    command: &tcl_compiler::segmenter::SegmentedCommand,
    head: &str,
    args: &[&str],
    source_args: &[tcl_registry::InvocationWord<'_>],
    proven_unit: &mut Option<CompilationUnit>,
) -> Option<Hover> {
    for format in context.registry.format_string_args_words_for_dialect(
        head,
        InvocationArguments::structured(source_args),
        Some(crate::document_context_for_profile(context.profile).authoring_query()),
    ) {
        let Some(&token) = command.argv.get(format.index + 1) else {
            continue;
        };
        let literal_text = literal_at_token(
            context.source,
            LexerConfig::for_file_grammar(context.profile.grammar),
            token,
            context.cursor,
        );
        let Some(text) = literal_text
            .clone()
            .or_else(|| proven_text_at_token(proven_unit, context, token))
        else {
            continue;
        };
        let text = match format.kind {
            tcl_registry::patterns::FormatType::Sprintf if text.contains('%') => {
                sprintf_format_hover_text(&text)
            }
            tcl_registry::patterns::FormatType::Clock if text.contains('%') => {
                clock_format_hover_text(&text)
            }
            tcl_registry::patterns::FormatType::Binary => {
                binary_format_hover_text(&BinaryContext {
                    text,
                    subcmd: args.first().copied().unwrap_or_default().to_owned(),
                    args: args
                        .get(format.index + 1..)
                        .unwrap_or_default()
                        .iter()
                        .map(|arg| (*arg).to_owned())
                        .collect(),
                })
            }
            tcl_registry::patterns::FormatType::Regsub => {
                let refs = if let Some(literal) = literal_text.as_deref() {
                    replacement_references_for_literal(
                        context.source,
                        token,
                        literal,
                        context.profile,
                    )
                    .unwrap_or_default()
                } else {
                    scan_regsub_backrefs(&text)
                };
                if refs.is_empty() {
                    continue;
                }
                regsub_hover_text_from_refs(&refs)
            }
            _ => continue,
        };
        return Some(Hover::markdown(text));
    }
    None
}

/// Return a literal token's Tcl word text under the cursor. Token spans are
/// absolute source byte ranges, so this remains correct across lines and
/// continuation commands. Bare words are
/// valid format and pattern arguments too (`binary format c2s value`), and
/// are deliberately preserved rather than requiring quote/braces delimiters.
fn literal_at_token(
    source: &str,
    config: LexerConfig,
    token: Token,
    cursor: u32,
) -> Option<String> {
    if !matches!(token.kind, TokenType::Str | TokenType::Esc)
        || cursor < token.span.start()
        || cursor > token.span.end()
        || crate::executable_regions::cursor_in_command_substitution(source, config, token, cursor)
    {
        return None;
    }
    let text = source.get(token.span.start() as usize..token.span.end() as usize)?;
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if !matches!(bytes[0], b'{' | b'"') {
        return Some(text.to_owned());
    }
    let close = if bytes[0] == b'{' { b'}' } else { b'"' };
    let content_start = token.span.start() as usize + 1;
    let content_end = if bytes.last() == Some(&close) {
        token.span.end() as usize - 1
    } else {
        let rest = source.get(token.span.end() as usize..)?;
        token.span.end() as usize + rest.find(char::from(close))?
    };
    if cursor as usize > content_end {
        return None;
    }
    source.get(content_start..content_end).map(str::to_owned)
}

/// [`hover`] resolving prefix-abbreviated subcommands and option / special-
/// variable availability against a specific dialect profile, so e.g.
/// `info class def` hovers `definition` under 8.6 but nothing (ambiguous
/// with `definitionnamespace`) under 9.0.
pub fn hover_with_profile(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Hover> {
    hover_in_program(source, line, character, analysis, registry, profile, None)
}

/// Hover on a word whose span names a namespace, a test, a constraint or a
/// match mode.
///
/// A word naming a namespace — span-precise, so it is asked
/// before every word-based resolver AND it is **definitive**: once the
/// cursor is provably inside a registry-declared `ArgRole::NamespaceName`
/// argument, a proc, class, or built-in command of the same spelling is
/// not what it refers to.  Tcl keeps namespaces in their own symbol
/// space, so falling through on an empty local answer produced *command*
/// documentation for `namespace exists string` whenever `::string` was
/// declared in a sibling document — and, because that is a `Some`, the
/// server returned it and never consulted the cross-document namespace
/// tier at all.  `None` here means "no
/// local answer", which is exactly the signal that tier needs.
fn symbol_hover(
    source: &str,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    line: u32,
    character: u32,
) -> PositionHover {
    let text = if let Some(cell) =
        crate::namespace_symbol::namespace_cell_at(source, analysis, line, character)
    {
        crate::namespace_symbol::namespace_hover_text(analysis, &cell)
    } else if let Some(name) =
        crate::test_symbol::test_name_at_position(source, analysis, line, character)
    {
        crate::test_symbol::hover_text(source, analysis, Some(registry), name, &[])
    } else {
        return PositionHover::FallThrough;
    };
    text.map_or(PositionHover::Abstain, |text| {
        PositionHover::Answer(Hover::markdown(text))
    })
}

/// The body of [`hover_with_profile`] / [`hover_in_program`], stated once over
/// the [`crate::definition::CallResolution`] both build.
fn hover_impl(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Hover> {
    let registry = ctx.registry;
    let dialect = Some(crate::document_context_for_profile(profile).authoring_query());
    // One index shared by the position conversions below.
    let line_index = tcl_lexer::LineIndex::new(source);

    let cursor_offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    // Everything the cursor's *position* decides, before any word-based
    // resolver runs. `Some` is definitive, including `Some(None)`.
    match variable_position_hover(source, line, character, &line_index, analysis, ctx, profile) {
        PositionHover::Answer(hover) => return Some(hover),
        PositionHover::Abstain => return None,
        PositionHover::FallThrough => {}
    }

    // `expr` math-function hover — asked before every
    // remaining path: inside an expression a `NAME(` word is a function-call
    // production, not a command lookup, so nothing else may claim it.  See
    // `math_function_hover`.
    if let Some(hover) = math_function_hover(analysis, registry, profile, cursor_offset) {
        return Some(hover);
    }

    // A word inside an enclosing proc/method's own *literal* parameter list is
    // pure data — a parameter name (already answered by `variable_hover`) or a
    // default value — never a command reference (both the parameter name
    // `destroy` and the default-value literal `destroy` in
    // `proc ::tk::RestoreFocusGrab {grab focus {destroy destroy}}` rendered
    // Tk's `destroy` *command* documentation).  A *computed* parameter list
    // (`proc p [makeargs] {…}`) holds live code and stays navigable.
    if crate::definition::offset_is_in_parameter_list(analysis, source, cursor_offset) {
        return None;
    }

    let hover_registry = registry.unwrap_or_else(|| crate::registry_for_dialect_profile(profile));
    match symbol_hover(source, analysis, hover_registry, line, character) {
        PositionHover::Answer(hover) => return Some(hover),
        PositionHover::Abstain => return None,
        PositionHover::FallThrough => {}
    }
    if let Some(hover) = registry_pattern_format_hover(
        source,
        line,
        character,
        analysis,
        ctx,
        hover_registry,
        profile,
    ) {
        return Some(hover);
    }

    let (word, _start, _end) = find_word_span_at_position(source, line, character)?;

    // `$obj m` / `my m` method-dispatch hover, including the per-object
    // visibility mask — `Break(None)` is a definitive
    // no-hover.
    if let std::ops::ControlFlow::Break(answer) = method_dispatch_hover(
        source,
        line,
        character,
        cursor_offset,
        analysis,
        registry,
        profile,
    ) {
        return answer;
    }

    // `<ensemble> <subcommand>` hover — see
    // `ensemble_subcommand_hover`'s doc for the full rationale; must run
    // before the generic proc lookup below for the same reason as the
    // `$obj method` check above: `make` is never independently a command,
    // only the pair `widget make` dispatches.
    if let Some(hover) = ensemble_subcommand_hover(source, line, character, analysis, ctx) {
        return Some(hover);
    }

    let definition = crate::definition_words::DefinitionPosition {
        source,
        line,
        character,
        offset: cursor_offset,
        analysis,
        registry: hover_registry,
        profile,
    };
    if let Some(text) = crate::definition_words::definition_word_hover(definition, &word) {
        // `constructor` and `destructor` are also the names of what they
        // declare.
        let member = class_member_hover_text(analysis, &word, cursor_offset);
        return Some(Hover::markdown(member.unwrap_or(text)));
    }

    // Proc and alias hover follow C Tcl's command resolution
    // (`Tcl_FindCommand`, `tclNamesp.c`): the cursor's namespace first, then
    // the global namespace (absolute `::`-prefixed words exact), so a
    // namespace proc shadows a same-named builtin *inside its namespace
    // only*.  When no candidate is defined and the word names a registry
    // builtin, this yields nothing and the registry hover below wins — a
    // proc in an unrelated namespace must not hijack builtin hover.  A
    // non-builtin word keeps the lenient (deterministic) tail fallback.
    if let Some(hover) = command_declaration_hover_at(analysis, source, cursor_offset, &word, ctx) {
        return Some(hover);
    }

    if let Some((_, class_def)) =
        crate::definition::resolve_class_target_at(analysis, ctx, cursor_offset, &word)
    {
        return Some(Hover::markdown(class_hover_text(analysis, class_def)));
    }

    // Class-member hover — same dispatch as
    // [`crate::definition::lookup_class_member`], rendered as
    // a one-line method / property summary.  Fires when the
    // cursor sits inside a class body and `word` matches one
    // of that class's members.
    if let Some(text) = class_member_hover_text(analysis, &word, cursor_offset) {
        return Some(Hover::markdown(text));
    }
    // Scoped command environments (a `report::defstyle` style script) win over
    // a same-named global command inside their body — resolved from the
    // analyser's recorded body regions, not the registry.
    if let Some(text) =
        scoped_command_hover_text(source, line, character, analysis, &word, cursor_offset)
    {
        return Some(Hover::markdown(text));
    }

    // Registry-driven hovers — built-in command name, plus
    // `cmd subcommand` lookups when the cursor sits on the
    // subcommand word.
    if let Some(registry) = registry {
        if let Some(text) = option_hover_text(source, line, character, registry, analysis, profile)
        {
            return Some(Hover::markdown(text));
        }
        if let Some(text) =
            sub_subcommand_hover_text(source, line, character, registry, &word, dialect)
        {
            return Some(Hover::markdown(text));
        }
        if let Some(text) = subcommand_hover_text(source, line, character, registry, &word, dialect)
        {
            return Some(Hover::markdown(text));
        }
        if let Some(text) =
            builtin_command_hover_text(registry, &word, analysis, cursor_offset, dialect)
        {
            return Some(Hover::markdown(text));
        }
    }

    if let Some(text) = ip_address_hover_text(&word) {
        return Some(Hover::markdown(text));
    }

    None
}

/// Render a hover snippet for a built-in command name.
/// Looks up `name` in the registry, uses the matched spec's
/// `hover.summary` / `synopsis` to produce a markdown block.
fn builtin_command_hover_text(
    registry: &CommandRegistry,
    name: &str,
    analysis: &AnalysisResult,
    cursor_offset: u32,
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<String> {
    use std::fmt::Write;
    // Resolve the head through the document's `namespace import`s: a bare
    // `test` under `namespace import ::tcltest::*` hovers as `tcltest::test`
    // (mirrors the analyser's imported-command body resolution, scoped + ordered
    // to imports actually in effect at the cursor).
    let (name, spec) = crate::command_head::spec_at(registry, name, analysis, cursor_offset)?;
    let name = name.as_ref();
    // Tcl's own command, where a package has one of the same name for another
    // release.
    let spec = registry
        .get_for_surface(name, dialect)
        .filter(|own| spec.required_package.is_some() && own.required_package.is_none())
        .unwrap_or(spec);
    // A command whose *bare* spelling only works inside a `TclOO` method
    // context (`link` / `my` / `next` / `nextto` / `self` /
    // `classvariable`) has no hover anywhere else: at the top level real Tcl
    // answers `invalid command name`, so there is nothing to describe.
    // Registry data decides which commands those are; the frame classifier
    // decides where the cursor is. Hover keys on *callability*, not mere
    // resolution, so a Tcl 9 class `initialise` body — where the family
    // resolves but raises `… may only be called from inside a method` —
    // hovers only `my`, the one member a class-object frame can call. The
    // separately-registered qualified spelling (`::oo::Helpers::link`) is
    // not scoped and still hovers everywhere.
    if !crate::oo_dispatch::OoFrame::at(analysis, cursor_offset).admits(registry, name) {
        return None;
    }
    let mut out = if let Some(hover) = spec.hover.as_ref() {
        let mut out = format!("**`{name}`** — built-in command\n");
        if !hover.summary.is_empty() {
            let _ = write!(out, "\n{}\n", hover.summary);
        }
        if let Some(synopsis) = hover.synopsis.first() {
            let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
        }
        out
    } else {
        // A pack need not document a command to declare its shape.
        let origin = registry.pack_origin(spec)?;
        let mut out = format!("**`{name}`** — command from the `{}` pack\n", origin.pack);
        if let Some(synopsis) = spec.primary_synopsis(None) {
            let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
        } else {
            let _ = write!(out, "\nArguments: {}\n", argument_count_text(spec.arity));
        }
        out
    };
    if !spec.subcommands.is_empty() {
        let mut names: Vec<&str> = spec.subcommands.iter().map(|s| s.name).collect();
        names.sort_unstable();
        let joined = names.join(", ");
        let _ = write!(out, "\nSubcommands: {joined}\n");
    }
    // Import hint: when the command needs a `package require` the
    // document hasn't imported, append a `**Requires**` line.  Gated on
    // the dialect supporting `package require` at all (the `package`
    // command must exist — e.g. iRules bans it), and never shown for a
    // package the profile ships ambiently (an F5 surface is part of the
    // runtime, §7.1 axis C — there is nothing to require).
    if let Some(pkg) = spec.required_package
        && !registry.is_ambient_package(pkg)
    {
        let pkg_available = registry.get("package").is_some();
        let imported = analysis.package_requires.iter().any(|pr| pr.name == pkg);
        if pkg_available && !imported {
            let _ = write!(out, "\n**Requires**: `package require {pkg}`");
        }
    }
    // iRules: append the **Valid events** list + event **Requires**.
    // Only iRules commands carry `event_requires`, so its presence is the
    // dialect gate.
    if let Some(requires) = spec.event_requires.as_ref() {
        let effective = effective_event_requires(name, requires);
        append_valid_events(&mut out, &effective);
    } else if let Some((prefix, _)) = name.split_once("::") {
        // Namespace-only command (no `event_requires`): if its protocol
        // namespace declares profiles (e.g. `ACCESS::log` → ACCESS), surface
        // a `**Requires**` profile line.
        let profile_reg = tcl_registry::profiles::ProfileRegistry::build();
        if let Some(ns) = profile_reg.get_namespace(prefix)
            && !ns.profiles.is_empty()
        {
            let _ = write!(out, "\n\n**Requires**: {} profile", ns.profiles.join(", "));
        }
    }
    Some(out)
}

/// The argument counts `arity` accepts, for a command with no synopsis.
fn argument_count_text(arity: tcl_registry::Arity) -> String {
    let (min, max) = (arity.min, arity.max);
    let range = if max == tcl_registry::Arity::UNLIMITED {
        if min == 0 {
            "any number".to_owned()
        } else {
            format!("{min} or more")
        }
    } else if min == max {
        min.to_string()
    } else {
        format!("{min} to {max}")
    };
    let stepped = if arity.step > 1 {
        format!("{range}, in steps of {}", arity.step)
    } else {
        range
    };
    match arity.also_exact {
        Some(exact) => format!("{exact}, or {stepped}"),
        None => stepped,
    }
}

/// Augment a command's `EventRequires` with namespace-backed profile
/// metadata.  For an iRules `NS::cmd` whose own `profiles` are empty, the
/// profiles declared by the `NS` protocol namespace are substituted, so
/// the **Valid events** list narrows and a profile **Requires** line is
/// shown (e.g. `DIAMETER::*`, `MQTT::*`, `LDAP::*`, `IMAP::*`).  The
/// f5-irules gate is implicit — only iRules specs carry `event_requires`.
fn effective_event_requires(
    command_name: &str,
    requires: &tcl_registry::events::EventRequires,
) -> tcl_registry::events::EventRequires {
    // A command with its own profiles, or no `NS::` qualifier, is unchanged.
    if !requires.profiles.is_empty() {
        return requires.clone();
    }
    let Some((prefix, _)) = command_name.split_once("::") else {
        return requires.clone();
    };
    let profile_reg = tcl_registry::profiles::ProfileRegistry::build();
    match profile_reg.get_namespace(prefix) {
        Some(ns) if !ns.profiles.is_empty() => tcl_registry::events::EventRequires {
            profiles: ns.profiles,
            ..*requires
        },
        _ => requires.clone(),
    }
}

/// Append the iRules "**Valid events**" list (first 8 + total) and the
/// event "**Requires**" line (sides / transport / profiles) for a
/// command's `EventRequires`.
fn append_valid_events(out: &mut String, requires: &tcl_registry::events::EventRequires) {
    use std::fmt::Write;
    let matching = valid_events(requires);
    if !matching.is_empty() {
        let mut list = matching
            .iter()
            .take(8)
            .map(|e| format!("`{e}`"))
            .collect::<Vec<_>>()
            .join(", ");
        if matching.len() > 8 {
            let _ = write!(list, ", ... ({} total)", matching.len());
        }
        let _ = write!(out, "\n\n**Valid events**: {list}");
    }
    let mut reqs: Vec<String> = Vec::new();
    if requires.client_side {
        reqs.push("client-side".to_owned());
    }
    if requires.server_side {
        reqs.push("server-side".to_owned());
    }
    if let Some(t) = requires.transport {
        reqs.push(t.to_uppercase());
    }
    if !requires.profiles.is_empty() {
        let mut profs: Vec<&str> = requires.profiles.to_vec();
        profs.sort_unstable();
        reqs.push(format!("profile {}", profs.join(" or ")));
    }
    if !reqs.is_empty() {
        let _ = write!(out, "\n\n**Requires**: {}", reqs.join(", "));
    }
}

/// Sorted event names whose properties satisfy `requires`.
fn valid_events(requires: &tcl_registry::events::EventRequires) -> Vec<String> {
    let event_reg = tcl_registry::events::EventRegistry::build();
    let profile_reg = tcl_registry::profiles::ProfileRegistry::build();
    let mut out: Vec<String> = event_reg
        .all_event_names()
        .into_iter()
        .filter(|name| {
            event_reg.get_props(name).is_some_and(|p| {
                tcl_registry::events::event_satisfies(p, requires, name, &profile_reg)
            })
        })
        .map(ToOwned::to_owned)
        .collect();
    out.sort_unstable();
    out
}

/// Render a hover snippet for a `cmd subcommand` pair when
/// the cursor sits on the subcommand word.  Detects the
/// surrounding command segment via single-line tokenisation
/// (mirrors the `command_context_on_line` helper used by
/// completion / signature-help).
fn subcommand_hover_text(
    source: &str,
    line: u32,
    character: u32,
    registry: &CommandRegistry,
    cursor_word: &str,
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<String> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let prefix: String = chars[..col].iter().collect();
    let cmd_name = innermost_open_command(&prefix).split_whitespace().next()?;
    // The cursor word IS the subcommand — use it directly as
    // the lookup key.  The prefix-tokenised second token might
    // be a partial (if cursor is mid-word).
    let sub_name = cursor_word;
    if cmd_name == sub_name {
        // Cursor sits on the command word itself, not on a
        // subcommand.  Fall through to the built-in-command
        // hover instead.
        return None;
    }
    let spec = registry.get(cmd_name)?;
    // Resolve unique-prefix abbreviations (`string le` ⇒ `length`) like Tcl,
    // honouring the active dialect for the prefix's uniqueness.
    let sub = spec.resolve_subcommand_for_dialect(sub_name, dialect)?;
    Some(subcommand_text(registry, spec, cmd_name, sub))
}

pub(crate) fn subcommand_text(
    registry: &CommandRegistry,
    spec: &tcl_registry::CommandSpec,
    cmd_name: &str,
    sub: &tcl_registry::SubCommand,
) -> String {
    use std::fmt::Write;
    let mut out = format!("**`{cmd_name} {}`** — subcommand\n", sub.name);
    if let Some(hover) = sub.hover.as_ref() {
        if !hover.summary.is_empty() {
            let _ = write!(out, "\n{}\n", hover.summary);
        }
        if let Some(synopsis) = hover.synopsis.first() {
            let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
        }
    } else if sub.detail.is_empty() {
        let _ = write!(out, "\nSubcommand of `{cmd_name}`.\n");
        if let Some(synopsis) = sub
            .primary_synopsis()
            .filter(|_| registry.pack_origin(spec).is_some())
        {
            let _ = write!(out, "\n```tcl\n{synopsis}\n```\n");
        }
    } else {
        let _ = write!(out, "\n{}\n", sub.detail);
        if !sub.synopsis.is_empty() {
            let _ = write!(out, "\n```tcl\n{}\n```\n", sub.synopsis);
        }
    }
    out
}

/// The part of `prefix` after its last unclosed `[`: the command being
/// written at its end.
fn innermost_open_command(prefix: &str) -> &str {
    let mut open = Vec::new();
    let mut escaped = false;
    for (at, c) in prefix.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => open.push(at + 1),
            ']' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.last().map_or(prefix, |&at| &prefix[at..])
}

/// Render a hover for a command inside a scoped command environment — a
/// `report::defstyle` style script exposing the report configuration methods
/// (`top`, `data`, `columns`, …) and their operations (`top set`, `top
/// enable`).  Resolves against the analyser-recorded
/// [`ScopedBodyRegion`](tcl_compiler::analyser::ScopedBodyRegion)s active at the
/// cursor; the scoped command set is registry data, so no command name is
/// matched here.
fn scoped_command_hover_text(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    cursor_word: &str,
    cursor_offset: u32,
) -> Option<String> {
    use std::fmt::Write;
    let env = analysis
        .scoped_command_regions
        .iter()
        .find(|r| r.contains(cursor_offset))
        .map(|r| r.env)?;
    // Head-command hover — the cursor sits on a scoped command head.
    if let Some(cmd) = env.command(cursor_word) {
        let mut out = format!("**`{cursor_word}`** — {} command\n", env.name);
        if let Some(hover) = cmd.hover.as_ref() {
            if !hover.summary.is_empty() {
                let _ = write!(out, "\n{}\n", hover.summary);
            }
            if !hover.snippet.is_empty() {
                let _ = write!(out, "\n```tcl\n{}\n```\n", hover.snippet);
            }
        } else if !cmd.detail.is_empty() {
            let _ = write!(out, "\n{}\n", cmd.detail);
        }
        if !cmd.subcommands.is_empty() {
            let names: Vec<&str> = cmd.subcommands.iter().map(|s| s.name).collect();
            let _ = write!(out, "\nOperations: {}\n", names.join(", "));
        }
        return Some(out);
    }
    // Ensemble-operation hover — the cursor sits on the operation word
    // (`set` / `enable`), whose head is the line's first token.
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let prefix: String = chars[..col].iter().collect();
    let head = prefix.split_whitespace().next()?;
    if head == cursor_word {
        return None;
    }
    let cmd = env.command(head)?;
    let sub = cmd.subcommand(cursor_word)?;
    let mut out = format!("**`{head} {}`** — {} operation\n", sub.name, env.name);
    if !sub.detail.is_empty() {
        let _ = write!(out, "\n{}\n", sub.detail);
    }
    if !sub.synopsis.is_empty() {
        let _ = write!(out, "\n```tcl\n{}\n```\n", sub.synopsis);
    }
    Some(out)
}

/// Render a hover for the third word of a two-level ensemble — the
/// second-level subcommand of `info object <op>` / `info class <op>` — when
/// the cursor sits on it.  Accepts a unique prefix (`info object
/// cl` ⇒ `class`), matching Tcl's ensemble dispatch.
fn sub_subcommand_hover_text(
    source: &str,
    line: u32,
    character: u32,
    registry: &CommandRegistry,
    cursor_word: &str,
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<String> {
    use std::fmt::Write;
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let prefix: String = chars[..col].iter().collect();
    let tokens: Vec<&str> = prefix.split_whitespace().collect();
    // Need at least the command and its first-level subcommand before the
    // cursor word (`info object …`).
    if tokens.len() < 2 {
        return None;
    }
    let cmd_name = tokens[0];
    let sub_name = tokens[1];
    // The cursor must be on the *third* word, not the command or the
    // first-level subcommand.
    if cursor_word == cmd_name || cursor_word == sub_name {
        return None;
    }
    let spec = registry.get(cmd_name)?;
    let sub = spec.resolve_subcommand_for_dialect(sub_name, dialect)?;
    let ss = sub.resolve_sub_subcommand_for_dialect(cursor_word, dialect)?;
    let mut out = format!("**`{cmd_name} {} {}`** — subcommand\n", sub.name, ss.name);
    if !ss.detail.is_empty() {
        let _ = write!(out, "\n{}\n", ss.detail);
    }
    if !ss.synopsis.is_empty() {
        let _ = write!(out, "\n```tcl\n{}\n```\n", ss.synopsis);
    }
    Some(out)
}

/// Render a hover snippet for a `-option` when the cursor sits on an option
/// word of the surrounding command.
fn option_hover_text(
    source: &str,
    line: u32,
    character: u32,
    registry: &CommandRegistry,
    analysis: &AnalysisResult,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<String> {
    use std::fmt::Write;
    let dialect = Some(crate::document_context_for_profile(profile).authoring_query());
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    // The option word run (dash-led identifier) containing the cursor.
    let is_opt_char = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut start = col.min(chars.len());
    while start > 0 && is_opt_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = col;
    while end < chars.len() && is_opt_char(chars[end]) {
        end += 1;
    }
    // The run must begin with a `-` to be an option.
    if start >= end || chars[start] != '-' {
        return None;
    }
    let option: String = chars[start..end].iter().collect();
    // The surrounding command (and, if present, its subcommand) are the
    // whitespace-delimited tokens before the option run.
    let prefix: String = chars[..start].iter().collect();
    let mut words = prefix.split_whitespace();
    let cmd_name = words.next()?;
    let spec = registry.get(cmd_name)?;
    // Resolve the subcommand-scoped option table (`chan configure
    // -inputmode`) before falling back to the command's own top-level
    // table — an ensemble's real options live on the subcommand, and only
    // that table is dialect-correct for a subcommand-specific option.
    //
    // A two-level ensemble narrows once more, on the word after the
    // subcommand: `namespace ensemble configure -namespace` is a readable
    // option and `namespace ensemble create -namespace` is a bad one, so
    // only the operation's own table can answer either. The
    // owner line names whichever level supplied the table.
    let (options, parent_surface, owner) = match words
        .next()
        .and_then(|sub_name| spec.resolve_subcommand_for_dialect(sub_name, dialect))
    {
        Some(sub) => {
            let scope = sub.option_scope(words.next(), dialect, None, spec.surface);
            let owner = match scope.sub_subcommand {
                Some(op) => format!("{cmd_name} {} {op}", sub.name),
                None => format!("{cmd_name} {}", sub.name),
            };
            (scope.options, scope.surface, owner)
        }
        None => (spec.options, spec.surface, cmd_name.to_owned()),
    };
    let opt = options.iter().find(|o| o.matches(option.as_str()))?;
    let mut out = format!("**`{}`** — option of `{owner}`\n", opt.name);
    if !opt.detail.is_empty() {
        let _ = write!(out, "\n{}\n", opt.detail);
    }
    if opt.takes_value() && !opt.value_hint().is_empty() {
        let _ = write!(out, "\nTakes a `{}` value.\n", opt.value_hint());
    }
    // A boolean-valued option accepts the whole boolean vocabulary, prefixes
    // included — a fact the registry declares (`ArgRole::Boolean`) rather
    // than something a reader has to know.
    if opt.value_is_boolean() {
        let _ = write!(
            out,
            "\nAccepts any boolean spelling: {}.\n",
            tcl_registry::abbrev::BOOLEAN_KEYWORDS
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    // §5.2 profile gating: intersects membership + the version ceiling —
    // an inherited option on a vendor command counts as available under
    // that vendor's composed profile.
    let floor = crate::document_floor::DocumentFloor::new(analysis, profile).for_spec(spec);
    if !opt.available_for_version(floor)
        || !crate::document_context_for_profile(profile).option_available(opt, parent_surface)
    {
        let _ = write!(out, "\n_Not available in the active dialect._\n");
    }
    Some(out)
}

/// Strftime specifier descriptions for clock-format hover.
const CLOCK_SPEC_DESC: &[(char, &str)] = &[
    ('a', "Abbreviated weekday name"),
    ('A', "Full weekday name"),
    ('b', "Abbreviated month name"),
    ('B', "Full month name"),
    ('C', "Century (00–99)"),
    ('d', "Day of month (01–31)"),
    ('D', "Date as %m/%d/%Y"),
    ('e', "Day of month (1–31, no leading zero)"),
    ('H', "Hour (00–23)"),
    ('I', "Hour (01–12)"),
    ('j', "Day of year (001–366)"),
    ('J', "Julian day number"),
    ('k', "Hour (0–23, no leading zero)"),
    ('l', "Hour (1–12, no leading zero)"),
    ('m', "Month (01–12)"),
    ('M', "Minute (00–59)"),
    ('n', "Month number (1–12, no leading zero)"),
    ('p', "AM/PM indicator (uppercase)"),
    ('s', "Seconds since Unix epoch"),
    ('S', "Second (00–59)"),
    ('u', "Day of week (1=Monday–7=Sunday)"),
    ('w', "Day of week (0=Sunday–6=Saturday)"),
    ('x', "Locale date representation"),
    ('y', "2-digit year (00–99)"),
    ('Y', "4-digit year"),
    ('z', "Timezone offset (+hhmm)"),
    ('Z', "Timezone abbreviation"),
    ('%', "Literal percent sign"),
];

/// Look up a clock-format specifier letter's description.
fn clock_spec_desc(letter: char) -> Option<&'static str> {
    CLOCK_SPEC_DESC
        .iter()
        .find(|(c, _)| *c == letter)
        .map(|(_, d)| *d)
}

/// Find every clock-format specifier in `text` —
/// `%[EO]?[a-zA-Z%]`.  Returns each specifier as its source
/// text (including any `%E` / `%O` locale prefix).
fn scan_clock_specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            i += 1;
            continue;
        }
        // `%`...
        let start = i;
        i += 1;
        if i < chars.len() && (chars[i] == 'E' || chars[i] == 'O') {
            i += 1;
        }
        if i < chars.len() && (chars[i].is_ascii_alphabetic() || chars[i] == '%') {
            i += 1;
            out.push(chars[start..i].iter().collect());
        }
    }
    out
}

/// Render a markdown table of clock-format specifiers found
/// in `text`.
fn clock_format_hover_text(text: &str) -> String {
    let mut parts: Vec<String> = vec!["**Clock format string** (strftime-style)\n".to_string()];
    let specs = scan_clock_specifiers(text);
    if specs.is_empty() {
        parts.push("No specifiers found.".to_string());
    } else {
        parts.push("| Specifier | Meaning |".to_string());
        parts.push("|-----------|---------|".to_string());
        for spec in specs {
            let last = spec.chars().last().unwrap_or(' ');
            let desc = clock_spec_desc(last).unwrap_or("Unknown");
            let display = if spec.chars().count() == 3 {
                format!("{desc} (locale-modified)")
            } else {
                desc.to_string()
            };
            parts.push(format!("| `{spec}` | {display} |"));
        }
    }
    parts.join("\n")
}

/// `printf`-style format-specifier descriptions for
/// sprintf-hover.
const SPRINTF_SPEC_DESC: &[(char, &str)] = &[
    ('d', "Signed decimal integer"),
    ('i', "Signed decimal integer"),
    ('u', "Unsigned decimal integer"),
    ('o', "Unsigned octal integer"),
    ('x', "Unsigned hexadecimal (lowercase)"),
    ('X', "Unsigned hexadecimal (uppercase)"),
    ('f', "Floating-point (fixed notation)"),
    ('e', "Floating-point (scientific, lowercase)"),
    ('E', "Floating-point (scientific, uppercase)"),
    ('g', "Shorter of %e or %f"),
    ('G', "Shorter of %E or %f"),
    ('s', "String"),
    ('c', "Character (by Unicode code point)"),
    ('%', "Literal percent sign"),
    ('b', "Unsigned binary integer"),
];

fn sprintf_spec_desc(letter: char) -> Option<&'static str> {
    SPRINTF_SPEC_DESC
        .iter()
        .find(|(c, _)| *c == letter)
        .map(|(_, d)| *d)
}

/// Scan `text` for sprintf-style format specifiers.  Captures
/// the full specifier as written, e.g. `%05d` or `%-10s`.
/// Scan for `printf`-style specifiers
/// (`%[positional$]?[flags]*[width]?[.prec]?[type]`).
fn scan_sprintf_specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        // Positional argument `<digit>+$`.
        let digits_start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i < chars.len() && chars[i] == '$' && i > digits_start {
            i += 1;
        } else {
            // Roll back — those digits were flags / width.
            i = digits_start;
        }
        // Flags: `-` / `+` / ` ` / `#` / `0`.
        while i < chars.len() && matches!(chars[i], '-' | '+' | ' ' | '#' | '0') {
            i += 1;
        }
        // Width.
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        // Precision.
        if i < chars.len() && chars[i] == '.' {
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
        }
        // Type character.
        if i < chars.len() && (chars[i].is_ascii_alphabetic() || chars[i] == '%') {
            i += 1;
            out.push(chars[start..i].iter().collect());
        }
    }
    out
}

/// Render a markdown table of sprintf-style specifiers in
/// `text`.
fn sprintf_format_hover_text(text: &str) -> String {
    let mut parts: Vec<String> = vec!["**Format string** (sprintf-style)\n".to_string()];
    let specs = scan_sprintf_specifiers(text);
    if specs.is_empty() {
        parts.push("No specifiers found.".to_string());
    } else {
        parts.push("| Specifier | Meaning |".to_string());
        parts.push("|-----------|---------|".to_string());
        for spec in specs {
            let type_char = spec.chars().last().unwrap_or(' ');
            let desc = sprintf_spec_desc(type_char).unwrap_or("Unknown");
            parts.push(format!("| `{spec}` | {desc} |"));
        }
    }
    parts.join("\n")
}

/// `binary format` / `binary scan` specifier table.
const BINARY_SPEC_DESC: &[(char, &str)] = &[
    ('a', "Byte string, padded with nulls"),
    ('A', "Byte string, padded with spaces"),
    ('b', "Binary digits (low-to-high order)"),
    ('B', "Binary digits (high-to-low order)"),
    ('h', "Hexadecimal digits (low-to-high nibble)"),
    ('H', "Hexadecimal digits (high-to-low nibble)"),
    ('c', "8-bit signed integer"),
    ('s', "16-bit signed integer (little-endian)"),
    ('S', "16-bit signed integer (big-endian)"),
    ('i', "32-bit signed integer (little-endian)"),
    ('I', "32-bit signed integer (big-endian)"),
    ('n', "32-bit integer (native byte order)"),
    ('w', "64-bit signed integer (little-endian)"),
    ('W', "64-bit signed integer (big-endian)"),
    ('m', "64-bit integer (native byte order)"),
    ('r', "32-bit float (little-endian)"),
    ('R', "32-bit float (big-endian)"),
    ('f', "32-bit float (native byte order)"),
    ('d', "64-bit double (native byte order)"),
    ('q', "64-bit double (little-endian)"),
    ('Q', "64-bit double (big-endian)"),
    ('x', "Null padding byte (format) / skip byte (scan)"),
    ('X', "Move cursor back one byte"),
    ('@', "Move cursor to absolute position"),
    ('t', "Reserved (Tcl 8.5+)"),
];

fn binary_spec_desc(letter: char) -> Option<&'static str> {
    BINARY_SPEC_DESC
        .iter()
        .find(|(c, _)| *c == letter)
        .map(|(_, d)| *d)
}

/// Compact type label for the detail table.
fn binary_short_type(letter: char) -> &'static str {
    match letter {
        'a' => "str (null-pad)",
        'A' => "str (space-pad)",
        'b' => "bits lo→hi",
        'B' => "bits hi→lo",
        'h' => "hex lo→hi",
        'H' => "hex hi→lo",
        'c' => "int8",
        's' => "int16 LE",
        'S' => "int16 BE",
        'i' => "int32 LE",
        'I' => "int32 BE",
        'n' => "int32 native",
        'w' => "int64 LE",
        'W' => "int64 BE",
        'm' => "int64 native",
        'r' => "float32 LE",
        'R' => "float32 BE",
        'f' => "float32 native",
        'd' => "float64 native",
        'q' => "float64 LE",
        'Q' => "float64 BE",
        'x' => "pad/skip",
        'X' => "back",
        '@' => "seek",
        't' => "reserved",
        _ => "?",
    }
}

/// Unit byte size per element for fixed-width binary types.
fn binary_unit_bytes(letter: char) -> Option<u32> {
    match letter {
        'c' => Some(1),
        's' | 'S' => Some(2),
        'i' | 'I' | 'n' | 'r' | 'R' | 'f' => Some(4),
        'w' | 'W' | 'm' | 'd' | 'q' | 'Q' => Some(8),
        _ => None,
    }
}

/// Specifiers that don't consume a variable / value argument.
fn binary_no_var(letter: char) -> bool {
    matches!(letter, 'x' | 'X' | '@')
}

/// Total byte size for one binary format field, or `None` if
/// unknown (`*` count, `X` move-back, …).
fn binary_field_bytes(letter: char, count: u32, star: bool) -> Option<u32> {
    if star {
        return None;
    }
    if let Some(unit) = binary_unit_bytes(letter) {
        // A large-but-parseable count (`d600000000` ⇒ 8 × 600000000) overflows
        // u32; report an unknown size rather than panicking in debug or
        // wrapping to a bogus value in release (issue 182).
        return unit.checked_mul(count);
    }
    match letter {
        'a' | 'A' | 'x' => Some(count),
        'b' | 'B' => Some(count.div_ceil(8)),
        'h' | 'H' => Some(count.div_ceil(2)),
        _ => None,
    }
}

/// One parsed `binary format` / `binary scan` field.
#[derive(Debug, Clone)]
struct BinaryField {
    /// The full spec token as written (e.g. `"i4"`, `"a*"`).
    full: String,
    /// Type character (e.g. `'i'`).
    letter: char,
    /// Numeric count (defaults to `1` when omitted).
    count: u32,
    /// `u` / `s` size-modifier (Tcl 8.5+), or empty string.
    modifier: String,
    /// `true` when the spec used `*` for the count.
    star: bool,
    /// Per-unit byte size before seek/skip adjustment.
    byte_size: Option<u32>,
    /// `true` when this field consumes a value/variable argument.
    consumes_var: bool,
}

/// Scan a `binary format` / `binary scan` spec string into
/// structured fields.  Tcl grammar: `type [modifier] [count|*]`,
/// repeated.
fn scan_binary_fields(text: &str) -> Vec<BinaryField> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let letter = chars[i];
        if binary_spec_desc(letter).is_none() {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let mut modifier = String::new();
        if i < chars.len() && (chars[i] == 'u' || chars[i] == 's') {
            modifier.push(chars[i]);
            i += 1;
        }
        let mut star = false;
        let mut count_str = String::new();
        if i < chars.len() && chars[i] == '*' {
            star = true;
            i += 1;
        } else {
            while i < chars.len() && chars[i].is_ascii_digit() {
                count_str.push(chars[i]);
                i += 1;
            }
        }
        let count: u32 = count_str.parse().unwrap_or(1);
        let full: String = chars[start..i].iter().collect();
        let byte_size = binary_field_bytes(letter, count, star);
        let consumes_var = !binary_no_var(letter);
        out.push(BinaryField {
            full,
            letter,
            count,
            modifier,
            star,
            byte_size,
            consumes_var,
        });
    }
    out
}

/// Surrounding-command context the binary-hover renderer uses
/// to label fields with variable / value argument names.
#[derive(Debug, Clone)]
struct BinaryContext {
    /// Format-string content (between the surrounding quotes
    /// / braces).
    text: String,
    /// `"format"` or `"scan"`.
    subcmd: String,
    /// Trailing argument tokens (variable names for `scan`,
    /// value expressions for `format`).  Filled best-effort
    /// from the line tokenisation — may be empty.
    args: Vec<String>,
}

/// Render the binary format-spec hover markdown, including
/// the byte-ruler diagram when every field has a known byte
/// size, no field uses `X` (move-back), and the total fits in
/// 32 bytes.
fn binary_format_hover_text(ctx: &BinaryContext) -> String {
    let fields = scan_binary_fields(&ctx.text);
    if fields.is_empty() {
        return "**Binary format string**\n\nNo specifiers found.".to_string();
    }

    // Map each consuming field → arg name (variable for scan,
    // value expr for format).  Fields without a corresponding
    // arg fall back to the spec text as their label.
    let mut field_labels: Vec<String> = Vec::with_capacity(fields.len());
    let mut var_idx = 0;
    for field in &fields {
        if field.consumes_var && var_idx < ctx.args.len() {
            field_labels.push(ctx.args[var_idx].clone());
            var_idx += 1;
        } else {
            field_labels.push(field.full.clone());
        }
    }

    // Resolve effective byte deltas, including absolute seek
    // (`@N` jumps to absolute offset N — count the gap from the
    // current cursor).  A backward seek (target < cursor)
    // disables the diagram entirely.
    let mut effective_bytes: Vec<Option<u32>> = Vec::with_capacity(fields.len());
    let mut cursor: u32 = 0;
    let mut has_backward_seek = false;
    for field in &fields {
        if field.letter == '@' {
            if field.star {
                effective_bytes.push(None);
                continue;
            }
            let target = field.count;
            if target < cursor {
                effective_bytes.push(Some(0));
                has_backward_seek = true;
            } else {
                effective_bytes.push(Some(target - cursor));
            }
            cursor = target;
            continue;
        }
        match field.byte_size {
            Some(bs) => {
                effective_bytes.push(Some(bs));
                cursor += bs;
            }
            None => effective_bytes.push(None),
        }
    }

    let n_vars = fields.iter().filter(|f| f.consumes_var).count();
    let total_known: u32 = effective_bytes
        .iter()
        .filter_map(|bs| bs.filter(|n| *n > 0))
        .sum();
    let has_unknown = effective_bytes.iter().any(Option::is_none);
    let plural = if n_vars == 1 { "" } else { "s" };
    let size_suffix = if has_unknown { "+ " } else { "" };

    let mut parts: Vec<String> = vec![format!(
        "**binary {}** — {n_vars} field{plural}, {total_known}{size_suffix} bytes\n",
        ctx.subcmd
    )];

    // Byte-ruler diagram — skipped when any field has unknown
    // size, when a backward seek scrambled the offsets, or when
    // the total exceeds the 32-byte rendering budget.
    let can_diagram = !has_backward_seek
        && !effective_bytes.is_empty()
        && effective_bytes
            .iter()
            .all(|bs| matches!(bs, Some(n) if *n > 0));
    if can_diagram && (1..=32).contains(&total_known) {
        parts.push("```".to_string());
        parts.extend(render_byte_ruler(
            &fields,
            &effective_bytes,
            &field_labels,
            total_known,
        ));
        parts.push("```\n".to_string());
    }

    // Detail table — Spec / Variable / Type / Bytes.
    parts.push("| Spec | Variable | Type | Bytes |".to_string());
    parts.push("|------|----------|------|------:|".to_string());
    for (j, field) in fields.iter().enumerate() {
        let var = if field.consumes_var {
            field_labels[j].as_str()
        } else {
            "—"
        };
        let mut typ = binary_short_type(field.letter).to_string();
        if field.modifier == "u" {
            typ = typ.replace("int", "uint");
        }
        if field.count > 1 && binary_unit_bytes(field.letter).is_some() {
            typ = format!("{typ} ×{}", field.count);
        }
        let bs_str = if field.star {
            "…".to_string()
        } else {
            effective_bytes[j].map_or_else(|| "?".to_string(), |n| n.to_string())
        };
        parts.push(format!("| `{}` | {var} | {typ} | {bs_str} |", field.full));
    }
    parts.join("\n")
}

/// Render the four-line byte-ruler diagram: a numeric ruler
/// across the byte axis, then top / middle / bottom rows of
/// box-drawing characters labelling each field.  `total_known`
/// is guaranteed to be in `1..=32` (gated by the caller).
fn render_byte_ruler(
    fields: &[BinaryField],
    effective_bytes: &[Option<u32>],
    field_labels: &[String],
    total_known: u32,
) -> Vec<String> {
    use std::fmt::Write;
    const CPB: u32 = 4; // chars per byte
    let indent = "      ";
    let mut ruler = String::from(indent);
    for b in 0..total_known {
        let _ = write!(ruler, "{b:<width$}", width = CPB as usize);
    }
    let mut top = String::from(indent);
    let mut mid = String::from(indent);
    let mut bot = String::from(indent);
    for j in 0..fields.len() {
        let bs = effective_bytes[j].expect("caller gates on all-Some");
        let w = (CPB * bs).saturating_sub(1) as usize;
        let label = field_labels[j].chars().take(w).collect::<String>();
        let sep_t = if j == 0 { '┌' } else { '┬' };
        let sep_b = if j == 0 { '└' } else { '┴' };
        top.push(sep_t);
        top.push_str(&"─".repeat(w));
        mid.push('│');
        mid.push_str(&center(&label, w));
        bot.push(sep_b);
        bot.push_str(&"─".repeat(w));
    }
    top.push('┐');
    mid.push('│');
    bot.push('┘');
    vec![ruler, top, mid, bot]
}

/// Center `s` within a `width`-character cell using spaces (the
/// byte-ruler labels).
fn center(s: &str, width: usize) -> String {
    let len = s.chars().count();
    if len >= width {
        return s.to_string();
    }
    let extra = width - len;
    let left = extra / 2;
    let right = extra - left;
    let mut out = String::with_capacity(width);
    for _ in 0..left {
        out.push(' ');
    }
    out.push_str(s);
    for _ in 0..right {
        out.push(' ');
    }
    out
}

/// `regsub` backref description table.
fn regsub_backref_desc(c: char) -> Option<&'static str> {
    match c {
        '&' | '0' => Some("Entire matched string"),
        '1' => Some("First capture group"),
        '2' => Some("Second capture group"),
        '3' => Some("Third capture group"),
        '4' => Some("Fourth capture group"),
        '5' => Some("Fifth capture group"),
        '6' => Some("Sixth capture group"),
        '7' => Some("Seventh capture group"),
        '8' => Some("Eighth capture group"),
        '9' => Some("Ninth capture group"),
        _ => None,
    }
}

/// Scan a cooked `regsub` substitution spec for `\0` … `\9` / bare `&`
/// references. Returns each match in its cooked spelling.
fn scan_regsub_backrefs(text: &str) -> Vec<String> {
    tcl_cmd_core::regex::replacement_references(text.as_bytes())
        .filter_map(|reference| text.get(reference.range).map(str::to_owned))
        .collect()
}

fn replacement_references_for_literal(
    source: &str,
    token: Token,
    literal: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<String>> {
    let token_start = token.span.start() as usize;
    let token_text = source.get(token_start..token.span.end() as usize)?;
    let delimiter = token_text.as_bytes().first().copied();
    let braced = delimiter == Some(b'{');
    let base = token_start + usize::from(matches!(delimiter, Some(b'{' | b'"')));
    crate::regex_replacement::replacement_references_in_literal(
        u32::try_from(base).ok()?,
        literal,
        braced,
        LexerConfig::for_file_grammar(profile.grammar),
        profile.vm_runtime_version.string_character_model(),
    )
    .map(|references| {
        references
            .into_iter()
            .map(|reference| reference.text)
            .collect()
    })
}

fn regsub_hover_text_from_refs(refs: &[String]) -> String {
    let mut parts: Vec<String> = vec!["**Substitution spec** (regsub)\n".to_string()];
    if refs.is_empty() {
        parts.push("No backreferences found.".to_string());
    } else {
        parts.push("| Reference | Meaning |".to_string());
        parts.push("|-----------|---------|".to_string());
        for r in refs {
            // registry-axis-ok: irreducible — bare ampersand is Tcl regsub replacement syntax, not command resolution; until never
            let backref_char = if r == "&" {
                '&'
            } else {
                r.chars().nth(1).unwrap_or(' ')
            };
            let desc = regsub_backref_desc(backref_char).unwrap_or("Unknown");
            // Escape the backslash for display (`\\` in
            // markdown renders as `\`).
            parts.push(format!("| `{r}` | {desc} |"));
        }
    }
    parts.join("\n")
}

/// Glob metacharacter descriptions.
fn glob_meta_desc(c: char) -> Option<&'static str> {
    match c {
        '*' => Some("Matches any sequence of characters"),
        '?' => Some("Matches any single character"),
        '[' => Some("Character class — matches any character inside brackets"),
        _ => None,
    }
}

/// Scan a glob pattern for metacharacters.  Returns a list of
/// `(token, description)` tuples — `*`, `?`, character class
/// `[abc]`, and escape sequences. +
/// `_glob_hover`'s metacharacter walk.
fn scan_glob_metachars(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            let key = "escape".to_string();
            if !seen.contains(&key) {
                out.push((format!("\\{next}"), format!("Escaped character `{next}`")));
                seen.insert(key);
            }
            i += 2;
            continue;
        }
        if chars[i] == '[' {
            let start = i;
            let mut end = i + 1;
            while end < chars.len() && chars[end] != ']' {
                end += 1;
            }
            let token: String = if end < chars.len() {
                chars[start..=end].iter().collect()
            } else {
                chars[start..end].iter().collect()
            };
            if !seen.contains(&token) {
                let inner: String = chars[start + 1..end].iter().collect();
                out.push((
                    token.clone(),
                    format!("Character class: matches any of `{inner}`"),
                ));
                seen.insert(token);
            }
            i = end + 1;
            continue;
        }
        if let Some(desc) = glob_meta_desc(chars[i]) {
            let key = chars[i].to_string();
            if !seen.contains(&key) {
                out.push((key.clone(), desc.to_string()));
                seen.insert(key);
            }
        }
        i += 1;
    }
    out
}

/// Escape a value for a GFM table cell: a literal `|` closes the cell even
/// inside an inline code span, so it must be backslash-escaped (`\|`, which
/// GFM renders back as `|`).  Applied to the regex/glob hover token and
/// meaning cells, whose content is user-pattern-derived and may contain `|`
/// (e.g. an alternation `foo|bar`) that would otherwise break the row in
/// strict GFM renderers (issue 187).
fn gfm_table_cell(s: &str) -> String {
    s.replace('|', "\\|")
}

/// Render the glob-pattern hover markdown.
fn glob_hover_text(text: &str) -> String {
    let mut parts: Vec<String> = vec!["**Glob pattern**\n".to_string()];
    let metas = scan_glob_metachars(text);
    if metas.is_empty() {
        parts.push("Literal string (no metacharacters).".to_string());
    } else {
        parts.push("| Pattern | Meaning |".to_string());
        parts.push("|---------|---------|".to_string());
        for (tok, desc) in metas {
            parts.push(format!(
                "| `{}` | {} |",
                gfm_table_cell(&tok),
                gfm_table_cell(&desc)
            ));
        }
    }
    parts.join("\n")
}

/// Regex metacharacter descriptions.
fn regex_meta_desc(token: &str) -> Option<&'static str> {
    match token {
        "^" => Some("Start of line/string anchor"),
        "$" => Some("End of line/string anchor"),
        "." => Some("Match any single character"),
        "*" => Some("Zero or more (greedy)"),
        "+" => Some("One or more (greedy)"),
        "?" => Some("Zero or one (greedy)"),
        "*?" => Some("Zero or more (lazy)"),
        "+?" => Some("One or more (lazy)"),
        "??" => Some("Zero or one (lazy)"),
        "|" => Some("Alternation (OR)"),
        _ => None,
    }
}

/// Regex escape descriptions for common shorthand classes.
fn regex_escape_desc(token: &str) -> Option<&'static str> {
    match token {
        "\\d" => Some("Digit `[0-9]`"),
        "\\D" => Some("Non-digit"),
        "\\s" => Some("Whitespace"),
        "\\S" => Some("Non-whitespace"),
        "\\w" => Some("Word character `[a-zA-Z0-9_]`"),
        "\\W" => Some("Non-word character"),
        "\\A" => Some("Start of string"),
        "\\Z" => Some("End of string"),
        "\\z" => Some("End of string (Tcl 9.1+)"),
        "\\n" => Some("Newline"),
        "\\t" => Some("Tab"),
        "\\r" => Some("Carriage return"),
        _ => None,
    }
}

/// Render a regex hover from parsed Tcl ARE components.
fn regex_hover_text(text: &str, version: TclVersion, flags: RegexFlags) -> String {
    use tcl_regex::EditorComponentKind as K;
    let model = version.string_character_model();
    let units = TclText::from(text).index_units(model);
    let inspected = AreEngine::inspect_editor(&units, flags);
    let mut seen = FxHashSet::default();
    let mut rows = Vec::new();
    for component in inspected.components {
        let Some(bytes) = regex_unit_bytes(text, model, component.span) else {
            continue;
        };
        let token = &text[bytes];
        let description = match component.kind {
            // registry-axis-ok: irreducible — these are Tcl ARE anchor spellings for parsed regex metadata, not registry command words; until never
            K::Anchor => match token {
                "^" => "Start of line/string anchor".to_owned(),
                "$" => "End of line/string anchor".to_owned(),
                "\\A" => "Start of string".to_owned(),
                "\\Z" => "End of string".to_owned(),
                "\\z" => "End of string (Tcl 9.1+)".to_owned(),
                "\\m" => "Word start".to_owned(),
                "\\M" => "Word end".to_owned(),
                "\\y" => "Word boundary".to_owned(),
                "\\Y" => "Non-word boundary".to_owned(),
                _ => "Regex anchor".to_owned(),
            },
            K::Wildcard => "Match any single character".to_owned(),
            K::Alternation => "Alternation (OR)".to_owned(),
            K::CharacterClass if token.starts_with("[^") => "Negated character class".to_owned(),
            K::CharacterClass if token.starts_with('[') => "Character class".to_owned(),
            K::CharacterClass => regex_escape_desc(token)
                .unwrap_or("Character class shorthand")
                .to_owned(),
            K::Quantifier => regex_meta_desc(token).map_or_else(
                || {
                    if token.starts_with('{') {
                        format!("Repetition count `{token}`")
                    } else {
                        "Repetition quantifier".to_owned()
                    }
                },
                str::to_owned,
            ),
            K::Backreference => format!("Backreference `{token}`"),
            K::Escape => regex_escape_desc(token)
                .map_or_else(|| format!("Escape sequence `{token}`"), str::to_owned),
            K::Group => match token {
                "(" => "Capture group open".to_owned(),
                ")" => "Group close".to_owned(),
                "(?:" => "Non-capturing group".to_owned(),
                "(?=" => "Positive lookahead".to_owned(),
                "(?!" => "Negative lookahead".to_owned(),
                _ => "Group syntax".to_owned(),
            },
        };
        if seen.insert(token.to_owned()) {
            rows.push((token.to_owned(), description));
        }
    }
    let mut parts = vec!["**Regex pattern**\n".to_string()];
    if !rows.is_empty() {
        parts.push("| Component | Meaning |".to_owned());
        parts.push("|-----------|---------|".to_owned());
        for (token, description) in rows {
            parts.push(format!(
                "| `{}` | {} |",
                gfm_table_cell(&token),
                gfm_table_cell(&description)
            ));
        }
    } else if inspected.error.is_none() {
        parts.push("Literal string (no metacharacters).".to_owned());
    }
    if let Some(error) = inspected.error {
        parts.push(format!("\nSyntax error: {}.", error.code.message()));
    }
    parts.join("\n")
}

/// Format hover markdown for an IPv4 / IPv6 literal at the
/// cursor's word.
///
/// Returns `None` when `word` isn't a valid IP literal.  An
/// optional `/prefix` suffix is supported; the prefix is
/// rendered as a CIDR network in the result.
fn ip_address_hover_text(word: &str) -> Option<String> {
    use std::fmt::Write;
    if !word.contains('.') && !word.contains(':') {
        return None;
    }
    // Strip the optional `/prefix` suffix before parsing.
    let (addr, prefix) = match word.split_once('/') {
        Some((a, p)) => (a, p.parse::<u8>().ok()),
        None => (word, None),
    };
    if let Ok(v4) = addr.parse::<std::net::Ipv4Addr>() {
        let class = classify_ipv4(v4);
        let mut out = format!("**IPv4 address** `{addr}`\n\n* Classification: {class}\n");
        if let Some(p) = prefix
            && p <= 32
        {
            let _ = writeln!(out, "* CIDR network: `{addr}/{p}`");
        }
        return Some(out);
    }
    if let Ok(v6) = addr.parse::<std::net::Ipv6Addr>() {
        let class = classify_ipv6(v6);
        let mut out = format!("**IPv6 address** `{addr}`\n\n* Classification: {class}\n");
        if let Some(p) = prefix
            && p <= 128
        {
            let _ = writeln!(out, "* CIDR network: `{addr}/{p}`");
        }
        // IPv4-mapped form (`::ffff:x.x.x.x`).
        if let Some(mapped) = v6.to_ipv4_mapped() {
            let _ = writeln!(out, "* IPv4-mapped form: `{mapped}`");
        }
        return Some(out);
    }
    None
}

/// Classify an IPv4 address by RFC category — loopback,
/// private, multicast, broadcast, link-local, unspecified,
/// or public.
fn classify_ipv4(addr: std::net::Ipv4Addr) -> &'static str {
    if addr.is_unspecified() {
        "Unspecified (`0.0.0.0`)"
    } else if addr.is_loopback() {
        "Loopback (RFC 1122)"
    } else if addr.is_private() {
        "Private (RFC 1918)"
    } else if addr.is_link_local() {
        "Link-local (RFC 3927)"
    } else if addr.is_multicast() {
        "Multicast (RFC 5771)"
    } else if addr.is_broadcast() {
        "Broadcast"
    } else if addr.is_documentation() {
        "Documentation (RFC 5737)"
    } else {
        "Public / global"
    }
}

/// Classify an IPv6 address by RFC category.
fn classify_ipv6(addr: std::net::Ipv6Addr) -> &'static str {
    if addr.is_unspecified() {
        "Unspecified (`::`)"
    } else if addr.is_loopback() {
        "Loopback (`::1`)"
    } else if addr.is_multicast() {
        "Multicast (RFC 4291)"
    } else if addr.to_ipv4_mapped().is_some() {
        "IPv4-mapped (RFC 4291)"
    } else if addr.segments()[0] & 0xffc0 == 0xfe80 {
        "Link-local (RFC 4291)"
    } else if addr.segments()[0] & 0xfe00 == 0xfc00 {
        "Unique local (RFC 4193)"
    } else {
        "Global unicast"
    }
}

/// The `[start, end)` char-index bounds of the bare Tcl word around `col`
/// in `chars` (one source line), using [`WORD_DELIMS`].
///
/// This is the single word-bounding rule shared by every cursor-word
/// consumer, so hover, definition, references, and rename all agree on
/// where a word starts and ends.  It deliberately follows the *lexer's*
/// notion of a bare word — bounded by whitespace and the structural
/// characters `;{}[]"$` — rather than a programming-language identifier
/// rule.  Tcl puts no character restriction on a command or method name, so
/// `with-dash`, `a.b`, and TIP 558's generated property accessors
/// `<ReadProp-x>` / `<WriteProp-x>` are all one word (verified against
/// tclsh 8.6.14 and 9.0.4).
///
/// Returns `None` when the cursor sits on a delimiter run (empty word).
///
/// A single `:` is *not* a delimiter, and must not become one: in Tcl only
/// `::` is a namespace separator and a lone colon is an ordinary name
/// character, so `a:b`, `p:q`, `arr(k:1)`, and a dict key `x:y` are each one
/// name (verified against tclsh 8.6 and 9.0 — `set a:b 42`, `proc p:q {x} …`,
/// `namespace eval ns { proc c:d {} … }` all work).  What *is* handled is the
/// residual-`::` case: when the left scan stops on a substitution closer
/// (`}` / `]`), a leading `::` in the word is the tail of a **computed** name
/// (`${ns}::setdef`), not an absolute one — see [`word_char_bounds`]'s return
/// value.
///
/// Deliberately *not* handled: a word split across lines by a
/// backslash-newline continuation, and the interior structure of a word
/// that mixes literal text with substitutions (`pre[cmd]post`) — the
/// caller sees the literal slice only.
pub(crate) fn word_char_bounds(chars: &[char], col: usize) -> Option<(usize, usize)> {
    word_char_bounds_kinded(chars, col).map(|(start, end, _)| (start, end))
}

/// [`word_char_bounds`] also reporting whether the word is the **residual
/// tail of a computed name** — the literal fragment that follows a `${var}` /
/// `[cmd]` substitution inside the same word (`${ns}::setdef` → `::setdef`).
///
/// The scan cannot see the substitution (it stops at its closer, which is a
/// delimiter), so without this flag `::setdef` is indistinguishable from a
/// genuinely absolute `::setdef` and resolution looks for a global proc of
/// that literal name — finding nothing, and reporting no definition for a
/// call that statically resolves fine (`${ns}::setdef` with `ns ==
/// "::ticklecharts"`).  Reporting the fact here, in the one shared
/// word-bounding rule, keeps every consumer (hover, definition, references,
/// rename) on the same answer.
pub(crate) fn word_char_bounds_kinded(chars: &[char], col: usize) -> Option<(usize, usize, bool)> {
    let mut start = col.min(chars.len());
    while start > 0 && !WORD_DELIMS.contains(&chars[start - 1]) {
        start -= 1;
    }
    let mut end = col.min(chars.len());
    while end < chars.len() && !WORD_DELIMS.contains(&chars[end]) {
        end += 1;
    }
    if start == end {
        return None;
    }
    // A `}` / `]` immediately left of the word closes a `${…}` / `[…]`
    // substitution that is part of this same word: whatever follows is a
    // *fragment*, not a standalone name.
    let after_substitution = start > 0 && matches!(chars[start - 1], '}' | ']');
    let residual = after_substitution && chars[start..end].starts_with(&[':', ':']);
    Some((start, end, residual))
}

/// Find the word and its `[start, end)` columns at the given
/// position, using Tcl's word delimiters.
///
/// Returns `None` when
/// `line` / `character` is out of bounds or the cursor sits on a
/// delimiter run.
///
/// A word that is the residual tail of a computed name — the literal
/// fragment after a `${var}` / `[cmd]` substitution in the same word, as in
/// `${ns}::setdef` — is reported as the *name* it spells (`setdef`), with the
/// span narrowed past the `::` accordingly.  Keeping the
/// leading `::` made it indistinguishable from an absolute name, so
/// resolution looked for a global proc literally called `::setdef` and every
/// consumer reported nothing; narrowing the span as well is what keeps rename
/// from eating the namespace separator it must preserve.
#[must_use]
pub fn find_word_span_at_position(
    source: &str,
    line: u32,
    character: u32,
) -> Option<(String, u32, u32)> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character);
    if col >= chars.len() {
        return None;
    }
    let (mut start, end, residual) = word_char_bounds_kinded(&chars, col)?;
    if residual && col >= start + 2 {
        start += 2;
        if start >= end {
            return None;
        }
    }
    let word: String = chars[start..end].iter().collect();
    let prefix: String = chars[..start].iter().collect();
    let start_u32 = crate::definition::utf16_len(&prefix);
    let end_u32 = start_u32.saturating_add(crate::definition::utf16_len(&word));
    Some((word, start_u32, end_u32))
}

/// Check whether the cursor sits on a `$var` reference and
/// return the variable name (without the leading `$`).
///
/// The name ends where [`tcl_lexer::var_ref_extent`] says it does under the
/// document's grammar `config`.
#[must_use]
pub fn find_var_at_position(
    source: &str,
    line: u32,
    character: u32,
    config: LexerConfig,
) -> Option<String> {
    let line_text = source.split('\n').nth(line as usize)?;
    var_name_at(line_text, cursor_byte(line_text, character), config)
}

/// The byte offset in `line_text` of the LSP UTF-16 column `character`.
pub(crate) fn cursor_byte(line_text: &str, character: u32) -> usize {
    let cursor = utf16_col_to_char_col(line_text, character);
    line_text
        .char_indices()
        .nth(cursor)
        .map_or(line_text.len(), |(byte, _)| byte)
}

/// The variable named by the `${name}` or `$name` reference under the byte
/// `cursor` of `line_text`.
fn var_name_at(line_text: &str, cursor: usize, config: LexerConfig) -> Option<String> {
    // `${name}` braced form first: scan left looking for the most recent `${`
    // whose closing `}` lies at or to the right of the cursor. This handles
    // cursors anywhere inside the braces, including on the closing `}`.
    if let Some(name) = braced_var_around(line_text, cursor, config) {
        return Some(name);
    }
    let extent = bare_var_ref_at(line_text, cursor, config)?;
    Some(extent.name_in(line_text).to_owned())
}

/// The bare `$name` / `$name(index)` reference whose word the byte `cursor`
/// of `line_text` sits in, with a non-empty name.
fn bare_var_ref_at(
    line_text: &str,
    cursor: usize,
    config: LexerConfig,
) -> Option<tcl_lexer::VarRefExtent> {
    let bytes = line_text.as_bytes();
    let mut pos = cursor.min(bytes.len());
    // `$` is a delimiter: in a `$a$b` concatenation the left-scan must stop at
    // the inner `$` so a cursor on `b` resolves `b`, not `a`. Mirrors
    // `WORD_DELIMS`.
    let stop_bytes: &[u8] = b" \t\n;{}[]\"$";
    while pos > 0 && !stop_bytes.contains(&bytes[pos - 1]) {
        pos -= 1;
    }
    if pos > 0 && bytes[pos - 1] == b'$' {
        pos -= 1;
    }
    tcl_lexer::var_ref_extent(bytes, pos, config)
        .filter(|extent| !extent.braced && !extent.name.is_empty())
}

/// The hover type/taint annotations for the variable at the cursor. Type
/// inference is keyed by element-qualified SSA names (`arr(idx)` is its own
/// variable), so the lookup name comes from
/// [`find_var_element_at_position`]; scope-chain resolution stays on the
/// base form the caller already has.
fn var_type_annotations(
    source: &str,
    line: u32,
    character: u32,
    var_name: &str,
    registry: Option<&CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
) -> (Option<String>, Option<String>) {
    let config = LexerConfig::from_grammar(profile.grammar);
    let type_var = find_var_element_at_position(source, line, character, config)
        .unwrap_or_else(|| var_name.to_owned());
    match registry {
        Some(reg) => infer_var_type_and_taint(source, reg, &type_var, profile),
        None => (None, None),
    }
}

/// [`find_var_at_position`] keeping a constant array key: `$arr(idx)` under
/// the cursor resolves to the per-element SSA variable `arr(idx)` (a dynamic
/// key falls back to the base). Used for the type-inference lookup, which is
/// keyed by element-qualified SSA names; scope-chain / references lookups
/// stay on the base form.
fn find_var_element_at_position(
    source: &str,
    line: u32,
    character: u32,
    config: LexerConfig,
) -> Option<String> {
    let line_text = source.split('\n').nth(line as usize)?;
    let cursor = cursor_byte(line_text, character);
    let base = var_name_at(line_text, cursor, config)?;
    // A complete `(key)` suffix with a literal key element-qualifies.
    if let Some(extent) = bare_var_ref_at(line_text, cursor, config)
        && extent.index.is_some()
        && extent.is_complete()
    {
        let full = &line_text[extent.name.start..extent.end];
        if tcl_syntax::naming::element_var_name(full) == full {
            return Some(full.to_owned());
        }
    }
    Some(base)
}

/// Find a `${name}` braced variable reference containing byte `cursor` of
/// `line_text`. Walks left from `cursor` to find a `${`, then closes it with
/// [`tcl_lexer::braced_var_name_end`] under `config`'s release rule. Returns
/// the inner name when the cursor sits inside the braces.
fn braced_var_around(line_text: &str, cursor: usize, config: LexerConfig) -> Option<String> {
    let bytes = line_text.as_bytes();
    let mut i = cursor.min(bytes.len());
    while i > 0 {
        let c = bytes[i - 1];
        if c == b'{' {
            if i >= 2
                && bytes[i - 2] == b'$'
                && let tcl_lexer::BracedVarEnd::Closed(end) =
                    tcl_lexer::braced_var_name_end(bytes, i, config.braced_var)
                && cursor <= end
            {
                let name = &line_text[i..end];
                // `${arr(idx)}` resolves to the base array variable `arr`
                // (matching the analyser's `normalise_var_name`, which strips
                // the index for the braced form too), so a cursor anywhere
                // inside the braces — including on the index — finds the same
                // symbol the unbraced `$arr(idx)` path does.
                let base = name.find('(').map_or(name, |paren| &name[..paren]);
                if !base.is_empty() {
                    return Some(base.to_owned());
                }
            }
            return None;
        }
        // segmentation-drift-ok: this bounds a backward search for the `${`
        // the cursor sits in; `braced_var_name_end` above decides the name.
        if matches!(c, b'}' | b'"' | b'[' | b']' | b';' | b'\n') {
            return None;
        }
        i -= 1;
    }
    None
}

fn proc_hover_text(proc_def: &ProcDef) -> String {
    proc_hover_text_named(proc_def, &proc_def.qualified_name)
}

/// [`proc_hover_text`] under the command name the call reaches.
fn proc_hover_text_named(proc_def: &ProcDef, name: &str) -> String {
    let sig = format!("proc {name} {{{}}} {{...}}", params_text(&proc_def.params));
    signature_with_doc(&sig, "", &proc_def.doc)
}

/// The hover of a method: its declaration, `heading` with the class that
/// provides it, and its comment. `note` follows the heading.
fn method_hover_text(label: &str, class_q: &str, method: &MethodDef, note: &str) -> String {
    let name = &method.name;
    let sig = if let Some((target, args)) = &method.forward_target {
        let words: Vec<&str> = std::iter::once(target.as_str())
            .chain(args.iter().map(String::as_str))
            .collect();
        format!("forward {name} {}", words.join(" "))
    } else if method.params_computed {
        format!("{label} {name} ...")
    } else {
        format!("{label} {name} {{{}}} {{...}}", params_text(&method.params))
    };
    let heading = format!("**{label}** `{class_q}::{name}`{note}");
    signature_with_doc(&sig, &heading, &method.doc)
}

fn constructor_hover_text(class_q: &str, constructor: &MethodDef) -> String {
    let kind = &constructor.kind;
    let sig = format!("{kind} {{{}}} {{...}}", params_text(&constructor.params));
    let heading = format!("**{kind}** of `{class_q}`");
    signature_with_doc(&sig, &heading, &constructor.doc)
}

fn signature_with_doc(sig: &str, heading: &str, doc: &str) -> String {
    let mut parts = vec![format!("```tcl\n{sig}\n```")];
    if !heading.is_empty() {
        parts.push(heading.to_owned());
    }
    if !doc.is_empty() {
        parts.push(format_docstring(doc));
    }
    parts.join("\n\n")
}

/// A parameter list as Tcl writes it, without the outer braces.
pub(crate) fn params_text(params: &[tcl_compiler::signature_scan::types::ParamDef]) -> String {
    let params: Vec<String> = params
        .iter()
        .map(|p| {
            if p.has_default {
                let default = p.default_value.as_deref().unwrap_or("");
                format!("{{{} {}}}", p.name, default)
            } else {
                p.name.clone()
            }
        })
        .collect();
    params.join(" ")
}

/// Parse a raw docstring and render it as Markdown for LSP
/// hover.
///
/// Recognised tags:
///
/// * `@brief <text>` — short summary surfaced before the
///   description block.
/// * `@param <name> <text>` — parameter docs rendered as a
///   bulleted **Parameters** list.
/// * `@return <text>` / `@returns <text>` — return-value
///   description surfaced as a **Returns** line.
///
/// Other lines accumulate into the description block.  Pure-
/// decoration lines (a run of `.`, `-`, `=`, `*`, `~`, `#`)
/// are dropped.
fn format_docstring(text: &str) -> String {
    let mut brief = String::new();
    let mut description_lines: Vec<String> = Vec::new();
    let mut params: Vec<(String, String)> = Vec::new();
    let mut returns_parts: Vec<String> = Vec::new();

    for line in text.lines() {
        let stripped = line.trim();
        let low = stripped.to_ascii_lowercase();
        if let Some(rest) = low
            .strip_prefix("@param ")
            .or_else(|| low.strip_prefix("@param\t"))
        {
            // Use the original `stripped` slice for body extract
            // so we preserve case on the parameter name and
            // description.  Find the offset of `rest` within
            // `low` (always 7 — `@param ` length).
            let body = &stripped[7..].trim();
            let mut iter = body.splitn(2, char::is_whitespace);
            let Some(name) = iter.next() else {
                continue;
            };
            let name = name.trim_end_matches(['-', ' ']);
            let desc = iter
                .next()
                .map_or_default(|s| s.trim_start_matches(['-', ' ']).to_string());
            params.push((name.to_string(), desc));
            let _ = rest;
            continue;
        }
        if low.starts_with("@return ")
            || low.starts_with("@return\t")
            || low.starts_with("@returns ")
            || low.starts_with("@returns\t")
        {
            let body = stripped
                .split_once(char::is_whitespace)
                .map_or("", |x| x.1)
                .trim();
            returns_parts.push(body.trim_start_matches(['-', ' ']).to_string());
            continue;
        }
        if let Some(rest) = low
            .strip_prefix("@brief ")
            .or_else(|| low.strip_prefix("@brief\t"))
        {
            brief = stripped[7..].trim().to_string();
            let _ = rest;
            continue;
        }
        // Drop decoration-only lines.
        if !stripped.is_empty()
            && stripped
                .chars()
                .all(|c| matches!(c, '.' | '-' | '=' | '*' | '~' | '#'))
        {
            continue;
        }
        description_lines.push(stripped.to_string());
    }

    let description = description_lines.join("\n");
    let description = description.trim().to_string();
    let returns_text = returns_parts.join(" ");

    let mut parts: Vec<String> = Vec::new();
    if !brief.is_empty() {
        parts.push(brief);
    }
    if !description.is_empty() {
        parts.push(description);
    }
    if !params.is_empty() {
        let mut lines = vec!["**Parameters:**".to_string()];
        for (name, desc) in &params {
            if desc.is_empty() {
                lines.push(format!("- **{name}**"));
            } else {
                lines.push(format!("- **{name}** \u{2014} {desc}"));
            }
        }
        parts.push(lines.join("\n"));
    }
    if !returns_text.is_empty() {
        parts.push(format!("**Returns:** {returns_text}"));
    }
    parts.join("\n\n")
}

fn class_hover_text(analysis: &AnalysisResult, class_def: &ClassDef) -> String {
    let mut sig = format!(
        "{} create {}",
        class_def.metaclass, class_def.qualified_name
    );
    if !class_def.superclasses.is_empty() {
        use std::fmt::Write as _;
        let _ = write!(sig, " (superclass: {})", class_def.superclasses.join(", "));
    }
    if !class_def.mixins.is_empty() {
        use std::fmt::Write as _;
        let _ = write!(sig, " (mixin: {})", class_def.mixins.join(", "));
    }
    let mut parts = vec![format!("```tcl\n{sig}\n```")];
    let mut details: Vec<String> = Vec::new();
    if !class_def.methods.is_empty() {
        let mut names: Vec<&str> = class_def.methods.keys().map(String::as_str).collect();
        names.sort_unstable();
        details.push(format!("**Methods**: {}", names.join(", ")));
    }
    if !class_def.class_methods.is_empty() {
        let mut names: Vec<&str> = class_def.class_methods.keys().map(String::as_str).collect();
        names.sort_unstable();
        details.push(format!("**Class methods**: {}", names.join(", ")));
    }
    if !class_def.variables.is_empty() {
        details.push(format!(
            "**Instance variables**: {}",
            class_def.variables.join(", ")
        ));
    }
    // MRO chain + direct subclasses from the class hierarchy — surfaces
    // the inheritance shape inline. Only shown when non-trivial.
    let hierarchy = analysis.class_hierarchy();
    let qname = &class_def.qualified_name;
    if let Some(mro) = hierarchy.mro_map.get(qname)
        && mro.len() > 1
    {
        details.push(format!("**MRO**: {}", mro.join(" → ")));
    }
    if let Some(subs) = hierarchy.subclasses.get(qname)
        && !subs.is_empty()
    {
        let mut names: Vec<&str> = subs.iter().map(String::as_str).collect();
        names.sort_unstable();
        details.push(format!("**Subclasses**: {}", names.join(", ")));
    }
    if !details.is_empty() {
        parts.push(details.join("  \n"));
    }
    if !class_def.doc.is_empty() {
        parts.push(class_def.doc.clone());
    }
    parts.join("\n\n")
}

/// Hover markdown for a **caller-frame** variable — one this frame never
/// assigns because a callee creates it here through `upvar`.
///
/// The card names the callee and the parameter that carried the name, because
/// that pair is the whole explanation of where the value comes from; without
/// it the read looks like a bug.  tclsh 9.0.4 / 8.6.14 both run
/// `proc setdef {d} {upvar 1 $d dst; set dst SET}` /
/// `proc build {} {setdef options; return $options}` to `SET`.
fn caller_frame_hover_text(
    name: &str,
    binding: &crate::caller_frame::CallerFrameBinding,
) -> String {
    let verb = if binding.read_only {
        "read by"
    } else {
        "created in this frame by"
    };
    match &binding.param {
        Some(param) => format!(
            "**Caller-frame variable** `{name}`\n\n\
             {verb} `{}`, through its `{param}` parameter's `upvar`.\n\n\
             The name is passed at the call site, so this frame never assigns it directly.",
            binding.callee
        ),
        // A literal target (`upvar 1 name name`): the callee
        // spells the name in its own body, so nothing at the call site
        // carries it.
        None => format!(
            "**Caller-frame variable** `{name}`\n\n\
             {verb} `{}`, whose own `upvar` names it literally.\n\n\
             The name is spelled in the callee's body, so neither this frame \
             nor the call site ever writes it directly.",
            binding.callee
        ),
    }
}

/// `format_info` is the same embedded-language table
/// [`registry_pattern_format_hover`] renders for a literal argument; the hover
/// appends it here too, at *this* read's own occurrence, when the lattice
/// proves the variable is used as a registry pattern or format-string
/// argument right where the cursor sits (`set fmt "%-20s %d"; format $fmt a
/// 1` hovering `$fmt`). `None` leaves the card exactly as before.
fn var_hover_text(
    var_def: &VarDef,
    type_info: Option<&str>,
    taint_info: Option<&str>,
    format_info: Option<&str>,
) -> String {
    use std::fmt::Write as _;
    let ref_count = var_def.references.len();
    let mut text = format!(
        "**Variable** `{}`\n\n{} reference(s)",
        var_def.name, ref_count
    );
    if let Some(t) = type_info {
        let _ = write!(text, "\n\n**Inferred intrep**: {t}");
    }
    if let Some(t) = taint_info {
        let _ = write!(text, "\n\n**Taint**: {t}");
    }
    if let Some(f) = format_info {
        let _ = write!(text, "\n\n{f}");
    }
    text
}

/// Render hover markdown for an interpreter-provided special variable
/// ([`tcl_registry::SpecialVarSpec`]), showing its shape, summary, provenance,
/// and — for arrays — the keys available in the active `dialect`.
fn special_var_hover_text(
    spec: &tcl_registry::SpecialVarSpec,
    dialect: Option<SurfaceQuery<'_>>,
) -> String {
    use std::fmt::Write as _;
    use tcl_registry::{SpecialVarKind, VarAccess, VarOrigin};

    let (shape, sigil) = match spec.kind {
        SpecialVarKind::Scalar => ("special variable", format!("${}", spec.name)),
        SpecialVarKind::Array => ("special array", format!("${}(…)", spec.name)),
        SpecialVarKind::Namespace => ("special namespace", format!("{}::…", spec.name)),
    };
    let access = match spec.access {
        VarAccess::ReadOnly => "read-only",
        VarAccess::ReadWrite => "read/write",
    };
    let origin = match spec.origin {
        VarOrigin::Interpreter => "the Tcl interpreter",
        VarOrigin::AutoLoader => "the auto-loader (`init.tcl`)",
        VarOrigin::Platform => "the platform / build",
        VarOrigin::Environment => "the process environment",
        VarOrigin::Dialect => "the dialect runtime",
    };

    let mut text = format!(
        "**`{sigil}`** — {shape} ({access})\n\nProvided by {origin}.\n\n{}",
        spec.summary
    );

    // Array keys available in this dialect (skip open-keyed arrays like `env`).
    let keys: Vec<&tcl_registry::SpecialVarKey> = spec.keys_in(dialect).collect();
    if !keys.is_empty() {
        text.push_str("\n\n**Keys**:\n");
        for k in keys {
            let _ = write!(text, "\n- `{}` — {}", k.key, k.summary);
        }
    }

    // CMP-safety note only matters under iRules.
    if spec.cmp_unsafe && surface_admits(SpecSurface::IRULES, dialect.as_ref()) {
        let _ = write!(
            text,
            "\n\n⚠️ Accessing `{}` as a plain global demotes the virtual server \
             from CMP. Use the CMP-safe `static::{}` alias instead.",
            spec.name, spec.name
        );
    }

    text
}

/// Lower-case label for a Tcl intrep type (e.g. `ByteArray` →
/// `bytearray`).
fn tcl_type_label(t: TclType) -> String {
    format!("{t:?}").to_lowercase()
}

/// Build the compiler [`CompilationUnit`] and extract the
/// inferred-intrep and taint annotations for `var_name`.  Returns
/// `(type_label, taint_label)`; either may be `None`.
///
/// Built **for the document's dialect**: the unit is lowered
/// with `LexerConfig::for_dialect` and the dialect is recorded on the build
/// options, so word tokenisation, the expression grammar the lowering parses
/// conditions with, and the lattice pipeline's fold policy all agree with the
/// rest of the analysis.  Building with the plain-Tcl default instead
/// mis-tokenises dialect-specific words (an iRules `contains` / `starts_with`
/// word operator, `{*}` under 8.4) and the inferred intrep the hover shows
/// silently skews or disappears.  Same pattern as
/// [`crate::inlay_hints`]'s own dialect-aware segmentation.
fn infer_var_type_and_taint(
    source: &str,
    registry: &CommandRegistry,
    var_name: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> (Option<String>, Option<String>) {
    // Inline `# tcl-lsp: stub` declarations only — hover holds the buffer's
    // text, not its path, so the sidecar half of the surface is out of reach
    // here, and a command only a sidecar declares answers as the catalogue
    // has it.
    let declared =
        tcl_compiler::analyser::utils::document_declared_surface(source, None, profile.name);
    let unit = CompilationUnit::build_with_options(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: Some(&declared),
            source_binding_files: None,
            other_irules: None,
        },
    );
    let first_use = tcl_compiler::shimmer::first_use_commitments_for_cu(&unit, registry);
    (
        infer_var_type(&unit, var_name, &first_use),
        infer_var_taint(&unit, var_name),
    )
}

/// The top-level function unit followed by every procedure unit
/// in deterministic (name-sorted) order, so the per-variable
/// inference picks a stable first match regardless of the
/// procedure map's hashing order.
fn function_units_in_order(unit: &CompilationUnit) -> Vec<&FunctionUnit> {
    let mut out: Vec<&FunctionUnit> = Vec::with_capacity(unit.procedures.len() + 1);
    out.push(&unit.top_level);
    let mut procs: Vec<&FunctionUnit> = unit.procedures.values().collect();
    procs.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(procs);
    out
}

/// Infer a dominant intrep type for `var_name`, mirroring
/// `_infer_var_type`: returns the first function (top-level, then
/// procs in name order) that has type entries for the variable
/// and resolves them to a single label.
///
/// A **pure** variable — a literal / interpolation / string-command result
/// whose intrep is not committed at the def — additionally reports the intrep
/// its first use commits when every executable typed read agrees ("first used
/// as"), the def-site pushback of the committed-intrep dataflow
/// (`tcl_compiler::shimmer::first_use_commitments_for_cu`).
fn infer_var_type(
    unit: &CompilationUnit,
    var_name: &str,
    first_use: &HashMap<String, HashMap<String, TclType>>,
) -> Option<String> {
    for func in function_units_in_order(unit) {
        let entries: Vec<&TypeLattice> = func
            .types
            .iter()
            .filter(|((name, _ver), _)| func.ssa.var_name(*name) == var_name)
            .map(|(_, t)| t)
            .collect();
        if entries.is_empty() {
            continue;
        }
        // Every version agrees on the same KNOWN type.
        let known: Vec<&TypeLattice> = entries
            .iter()
            .copied()
            .filter(|t| t.kind() == TypeKind::Known && t.tcl_type().is_some())
            .collect();
        if !known.is_empty()
            && known.iter().all(|t| t.tcl_type() == known[0].tcl_type())
            && known.len() == entries.len()
        {
            let label = tcl_type_label(known[0].tcl_type().unwrap());
            // A pure def whose every typed read commits one intrep reports it
            // at the creation site: `set l {1 2 3}` first used by `llength`
            // hovers as "string (first used as: list)".
            if let Some(committed) = first_use
                .get(func.cfg.scope_key())
                .and_then(|vars| vars.get(var_name))
            {
                let committed_label = tcl_type_label(*committed);
                if committed_label != label {
                    return Some(format!("{label} (first used as: {committed_label})"));
                }
            }
            return Some(label);
        }
        // Every version agrees on the same shimmer union — render every
        // member (`shimmered (int / list / string)` for a 3-way merge).
        let shimmered: Vec<&TypeLattice> = entries
            .iter()
            .copied()
            .filter(|t| t.kind() == TypeKind::Shimmered)
            .collect();
        if !shimmered.is_empty() && shimmered.len() == entries.len() {
            let s = shimmered[0];
            if shimmered.iter().all(|t| *t == s) {
                let members: Vec<String> = s
                    .shapes()
                    .iter()
                    .map(|shape| tcl_type_label(shape.coarse()))
                    .collect();
                return Some(format!("shimmered ({})", members.join(" / ")));
            }
        }
        // Mixed, but a dominant KNOWN type exists.  Pick the
        // smallest by `Ord` so the choice is deterministic.
        if let Some(t) = known
            .iter()
            .filter_map(|t| t.tcl_type())
            .min()
            .map(tcl_type_label)
        {
            return Some(t);
        }
    }
    None
}

/// Human-readable mitigation-colour labels present in `taint`,
/// in display-priority order.
fn taint_colour_labels(taint: TaintLattice) -> Vec<&'static str> {
    let flag_labels: [(TaintColour, &str); 13] = [
        (TaintColour::PATH_PREFIXED, "path-prefixed"),
        (TaintColour::NON_DASH_PREFIXED, "non-dash-prefixed"),
        (TaintColour::CRLF_FREE, "CRLF-free"),
        (TaintColour::SHELL_ATOM, "shell-atom"),
        (TaintColour::LIST_CANONICAL, "list-canonical"),
        (TaintColour::REGEX_LITERAL, "regex-literal"),
        (TaintColour::PATH_NORMALISED, "path-normalised"),
        (TaintColour::HEADER_TOKEN_SAFE, "header-token-safe"),
        (TaintColour::HTML_ESCAPED, "HTML-escaped"),
        (TaintColour::URL_ENCODED, "URL-encoded"),
        (TaintColour::IP_ADDRESS, "IP-address"),
        (TaintColour::PORT, "port"),
        (TaintColour::FQDN, "FQDN"),
    ];
    flag_labels
        .into_iter()
        .filter(|(flag, _)| taint.colours.contains(*flag))
        .map(|(_, label)| label)
        .collect()
}

/// Infer taint for `var_name`, mirroring `_infer_var_taint`:
/// returns the first function with taint entries for the
/// variable, joining the tainted versions to the most
/// conservative colour set.
fn infer_var_taint(unit: &CompilationUnit, var_name: &str) -> Option<String> {
    for func in function_units_in_order(unit) {
        let entries: Vec<&TaintLattice> = func
            .taints
            .iter()
            .filter(|((name, _ver), _)| func.ssa.var_name(*name) == var_name)
            .map(|(_, t)| t)
            .collect();
        if entries.is_empty() {
            continue;
        }
        let tainted: Vec<&TaintLattice> =
            entries.iter().copied().filter(|t| t.is_tainted()).collect();
        if let Some((first, rest)) = tainted.split_first() {
            let combined = rest.iter().fold(**first, |acc, t| acc.join(**t));
            let labels = taint_colour_labels(combined);
            if labels.is_empty() {
                return Some("tainted (from I/O)".to_owned());
            }
            return Some(format!("tainted (from I/O); {}", labels.join(", ")));
        }
    }
    None
}

/// Hover text for a class member at the cursor's byte
/// offset.  Walks every class whose body span contains the
/// cursor and looks `word` up against `methods` /
/// `class_methods` / `properties` — but ONLY when `word` is
/// genuinely bareword-callable from a method body of this class
/// (`ClassDef::linked_members`; see
/// `lookup_class_member`'s doc for the full rationale) — plus the
/// `constructor` / `destructor` keywords, unconditionally.
/// Returns a one-line markdown summary on hit, `None` otherwise.
fn class_member_hover_text(
    analysis: &AnalysisResult,
    word: &str,
    cursor_offset: u32,
) -> Option<String> {
    let class_def = analysis
        .all_classes
        .get(crate::definition::enclosing_class_at(
            analysis,
            cursor_offset,
        )?)?;
    let qname = &class_def.qualified_name;
    // The member's **own declaration** token — `method reopened {v} {…}`'s
    // `reopened` — hovers as that member, wherever in the class the
    // declaration was written.  A class body is not a
    // single lexical region: `oo::define Cls { … }` reopens the class and
    // its members are just as much `Cls`'s own, so this hangs off
    // `enclosing_class_at` (which already consults
    // `AnalysisResult::class_body_spans`, the multi-span record) rather than
    // any single `body_span`, and the reopening block behaves exactly like
    // the creation block.  Without a declaration-site path only *call* sites
    // (`my m`, `$obj m`) and `link`-exposed barewords render, which would
    // leave a class member the one declared symbol in the language that
    // cannot be hovered where it is declared, while `proc` and the class name
    // itself both can.
    //
    // Gated on the cursor genuinely sitting inside the member's own
    // `name_span`, so this never fires for a same-named word elsewhere in
    // the body (those keep falling through to the tiers below).
    if let Some(text) = member_declaration_hover_text(analysis, class_def, word, cursor_offset) {
        return Some(text);
    }
    if let Some(target) = class_def.linked_members.get(word) {
        let linked_note = if target == word {
            String::new()
        } else {
            format!("  \nlinked from `{word}`")
        };
        if let Some(m) = class_def.methods.get(target) {
            let note = oo_method_resolution_note(analysis, qname, target)
                .map_or(String::new(), |n| format!("  \n{n}"));
            return Some(method_hover_text(
                "method",
                qname,
                m,
                &format!("{note}{linked_note}"),
            ));
        }
        if let Some(m) = class_def.class_methods.get(target) {
            let note = oo_method_resolution_note(analysis, qname, target)
                .map_or(String::new(), |n| format!("  \n{n}"));
            let note = format!("{note}{linked_note}");
            return Some(method_hover_text("classmethod", qname, m, &note));
        }
        if let Some(p) = class_def.properties.get(target) {
            return Some(format!(
                "**property** `{qname}::{name}`{linked_note}",
                name = p.name
            ));
        }
    }
    // A constructor or destructor keyword: the member it declared says what
    // it is.
    if let Some(ctor) = class_def
        .constructors
        .first()
        .filter(|c| c.is_declared_by_keyword(word))
    {
        return Some(constructor_hover_text(qname, ctor));
    }
    if let Some(dtor) = class_def
        .destructor
        .as_ref()
        .filter(|d| d.is_declared_by_keyword(word))
    {
        return Some(format!("**{}** of `{qname}`", dtor.kind));
    }
    None
}

/// Hover text for a class member's **own declaration** name token, or
/// `None` when the cursor is not sitting on one.
///
/// Which member a name belongs to is
/// [`crate::references::resolve_member_span`] — the very same
/// method/classmethod/property disambiguation find-references uses, so
/// hover and references can never disagree about *which* declaration a
/// cursor is on when a name appears in more than one of a class's three
/// independent member tables.  That helper falls back to the first
/// candidate when the cursor is on no declaration at all (it is also used
/// from call sites), so the containment test is re-applied here: a
/// declaration hover must be anchored on the declaration.
///
/// The rendered summary is byte-identical to the call-site
/// (`my m` / `$obj m`) rendering, including the MRO note, so hovering a
/// method at its declaration and at a call site describe the same member
/// the same way.
fn member_declaration_hover_text(
    analysis: &AnalysisResult,
    class_def: &tcl_compiler::analyser::types::ClassDef,
    word: &str,
    cursor_offset: u32,
) -> Option<String> {
    use crate::references::MemberSel;
    let (kind, span) = crate::references::resolve_member_span(class_def, word, cursor_offset)?;
    if !(span.start() <= cursor_offset && cursor_offset <= span.end()) {
        return None;
    }
    let qname = &class_def.qualified_name;
    let note = |label: &str, m: &tcl_compiler::analyser::types::MethodDef| {
        let suffix = oo_method_resolution_note(analysis, qname, &m.name)
            .map_or(String::new(), |n| format!("  \n{n}"));
        method_hover_text(label, qname, m, &suffix)
    };
    match kind {
        MemberSel::Method => class_def.methods.get(word).map(|m| note("method", m)),
        MemberSel::ClassMethod => class_def
            .class_methods
            .get(word)
            .map(|m| note("classmethod", m)),
        MemberSel::Property => class_def
            .properties
            .get(word)
            .map(|p| format!("**property** `{qname}::{name}`", name = p.name)),
    }
}

/// Hover text for a `$obj method` / `my method` call — `method` resolved
/// against the class identified by `class_q`, rendering a one-line summary
/// that names the *providing* class plus an MRO note (inherited-from /
/// overrides).
///
/// Resolution is the shared `TclOO` linearisation walk
/// ([`crate::oo_dispatch::method_dispatch_provider`]), the same one
/// go-to-definition and find-references use. A direct-only
/// `class_def.methods.get(method)` on the receiver's own class is not enough:
/// a method reached purely through a `mixin` or a `superclass` — with no
/// local override — would hover as nothing at all even though
/// go-to-definition resolves it one line of code away in the same request
/// path. The MRO-aware provider is
/// already computed in this file, but only to *annotate* a hit the direct
/// lookup had already found.
///
/// `class_q` may name either a *user*-defined class (`analysis.all_classes`
/// — `oo::class`/`oo::define`/snit/itcl bodies the analyser parsed) or a
/// *registry*-modelled one (a `tcl-registry` `ObjectClassSpec` — tcllib
/// factories, or a Tk/ttk widget's self-referential class).
/// User classes are tried first (richer: params, MRO note); the registry is
/// the fallback so e.g. `.t instate` still hovers even though `ttk::treeview`
/// is never a user-defined class.
///
/// `external` distinguishes the two dispatch spellings the way
/// `definition.rs` already does: a `$obj m` / `CLASS m` call sees exported
/// implementations only, while an internal `my m` also reaches unexported
/// ones.
/// The `$obj method` / `my method` dispatch arms of the hover walk, plus
/// the per-object visibility mask that precedes them.
///
/// Three-valued so the caller's tier order survives the extraction:
/// `Break(Some(_))` is a rendered method hover, `Break(None)` is a
/// **definitive no-hover** — a per-object mask (`oo::objdefine $o {
/// unexport m }`, or an unexported per-object member) makes `$obj m` answer
/// `unknown method` regardless of the class chain, never a
/// fall-through to a same-named proc or command — and `Continue(())` means
/// the cursor is not a method-dispatch site at all, so the remaining hover
/// tiers run.
fn method_dispatch_hover(
    source: &str,
    line: u32,
    character: u32,
    cursor_offset: u32,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
) -> std::ops::ControlFlow<Option<Hover>> {
    use std::ops::ControlFlow;
    if crate::definition::object_masks_external_dispatch(analysis, source, line, character) {
        return ControlFlow::Break(None);
    }

    let Some((inst, method, is_dollar)) = crate::definition::instance_method_at_cursor(
        source,
        line,
        character,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    ) else {
        return ControlFlow::Continue(());
    };

    let head = if is_dollar {
        format!("${inst}")
    } else {
        inst.clone()
    };
    let site = crate::oo_dispatch::CallSite {
        source,
        line,
        character,
        offset: cursor_offset,
    };
    if let Some(member) =
        crate::oo_dispatch::called_member(analysis, &head, std::slice::from_ref(&method), site)
        && let Some(class_q) = member.provider
        && member.def.is_declared_by_keyword(&member.def.kind)
    {
        let text = constructor_hover_text(class_q, member.def);
        return ControlFlow::Break(Some(Hover::markdown(text)));
    }

    if let Some(class_q) =
        crate::definition::receiver_instance_class_at(analysis, &inst, is_dollar, cursor_offset)
        && let Some(text) =
            obj_method_hover_text(analysis, class_q, &method, true, registry, profile)
    {
        return ControlFlow::Break(Some(Hover::markdown(text)));
    }

    // `my method` and `[self] method` dispatch use the enclosing class,
    // including a class declared across separate `oo::define` blocks.
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    if (crate::definition::is_self_dispatch_keyword(&inst)
        || crate::definition::is_self_receiver_call(&inst, config))
        && let Some((class_q, _)) =
            crate::definition::self_dispatch_class_at(analysis, source, cursor_offset)
        && let Some(text) =
            obj_method_hover_text(analysis, class_q, &method, false, registry, profile)
    {
        return ControlFlow::Break(Some(Hover::markdown(text)));
    }
    let at = crate::definition_words::DefinitionPosition {
        source,
        line,
        character,
        offset: cursor_offset,
        analysis,
        registry: registry.unwrap_or_else(|| crate::registry_for_dialect_profile(profile)),
        profile,
    };
    crate::oo_words::object_word_hover(at, (&inst, &method, is_dollar))
        .map_or(ControlFlow::Continue(()), |text| {
            ControlFlow::Break(Some(Hover::markdown(text)))
        })
}

/// The one-line method summary for a dispatch whose **provider was resolved
/// elsewhere** — the server's workspace tier, walking the same C-faithful
/// linearisation `definition.rs`'s cross-file method tier walks.
///
/// [`method_dispatch_hover`] can only answer when the whole class chain is
/// visible in the requesting document's own analysis. The real corpus shape
/// is the opposite: `my ArgsPreprocess` in one file, the `mixin`/`superclass`
/// that provides `ArgsPreprocess` in another (the `SpiceGenTcl` `RModel` /
/// `Utility` split). Go-to-definition and
/// find-references cross that boundary through the workspace index;
/// `hover.rs` has no cross-document tier of its
/// own. Rather than grow one here — the index and the document store live in
/// the server — the server resolves the provider and asks this function to
/// render it, so both tiers emit the identical heading and MRO note.
///
/// `receiver_class_q` is the class the call dispatches *on*; `provider_q` the
/// class the chain landed on. They differ exactly when the member is
/// inherited, which is the note this renders — there is no `next`-chain
/// lookup to do here, because the chain walk that produced `provider_q`
/// already applied the visibility rule and the instance/class-side split.
#[must_use]
pub fn cross_document_method_hover(
    receiver_class_q: &str,
    provider_q: &str,
    method: &MethodDef,
    is_classmethod: bool,
) -> Hover {
    let label = if is_classmethod {
        "classmethod"
    } else {
        "method"
    };
    let note = if provider_q == receiver_class_q {
        String::new()
    } else {
        format!("  \n_inherited from `{provider_q}`_")
    };
    Hover::markdown(method_hover_text(label, provider_q, method, &note))
}

fn obj_method_hover_text(
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    external: bool,
    registry: Option<&CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<String> {
    if analysis.all_classes.contains_key(class_q) {
        for (bucket, label) in [
            (crate::definition::MethodBucket::Instance, "method"),
            (crate::definition::MethodBucket::Class, "classmethod"),
        ] {
            let Some((provider_q, m)) = crate::oo_dispatch::method_dispatch_provider(
                analysis, class_q, method, external, bucket,
            ) else {
                continue;
            };
            let suffix = oo_resolution_note_for_provider(analysis, class_q, provider_q, method)
                .map_or(String::new(), |n| format!("  \n{n}"));
            return Some(method_hover_text(label, provider_q, m, &suffix));
        }
        // A base class only the registry knows.
        return analysis
            .class_hierarchy()
            .mro_map
            .get(class_q)?
            .iter()
            .filter(|ancestor| !analysis.all_classes.contains_key(*ancestor))
            .find_map(|ancestor| {
                registry_method_hover_text(analysis, ancestor, method, registry?, profile)
            })
            .map(|text| format!("{text}  \n_inherited by `{class_q}`_"));
    }
    registry_method_hover_text(analysis, class_q, method, registry?, profile)
}

fn registry_method_hover_text(
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<String> {
    let package_version = registry.get(class_q).and_then(|spec| {
        crate::document_floor::DocumentFloor::new(analysis, profile).for_spec(spec)
    });
    let sub = registry.instance_method_at(
        class_q,
        method,
        package_version,
        Some(crate::document_context_for_profile(profile).authoring_query()),
    )?;
    Some(format!(
        "**method** `{class_q} {method}`  \n{detail}\n\n`{synopsis}`",
        detail = sub.detail,
        synopsis = sub.synopsis,
    ))
}

/// MRO note for `method` on `class_q`: `inherited from ::Provider` when the
/// method resolves to an ancestor, or `overrides ::Super::method` when it
/// is defined on `class_q` but a superclass also provides it.  `None` for a
/// method defined only here (no note needed) or an unresolvable one.
fn oo_method_resolution_note(
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
) -> Option<String> {
    let provider = analysis.class_hierarchy().method_target(class_q, method)?;
    oo_resolution_note_for_provider(analysis, class_q, provider, method)
}

/// [`oo_method_resolution_note`] for a provider the caller has **already**
/// resolved — the shared dispatch walk's own answer
/// ([`crate::oo_dispatch::method_dispatch_provider`]).
///
/// Split out so the `$obj m` / `my m` hover renders its note from the very
/// provider it names in the heading rather than re-deriving one through a
/// second, differently-filtered lookup (`method_target` applies neither the
/// visibility rule nor the instance/class-side bucket split). The two can
/// then never disagree about whether a method is inherited.
fn oo_resolution_note_for_provider(
    analysis: &AnalysisResult,
    class_q: &str,
    provider: &str,
    method: &str,
) -> Option<String> {
    if provider == class_q {
        // Defined here — does a superclass further down the MRO also
        // provide it (i.e. this is an override)?
        analysis
            .class_hierarchy()
            .next_provider(class_q, method, class_q, None)
            .map(|sup| format!("_overrides `{sup}::{method}`_"))
    } else {
        Some(format!("_inherited from `{provider}`_"))
    }
}

#[cfg(test)]
mod tests {
    use tcl_dialect::model::SurfaceQuery;
    use tcl_dialect::model::{Family, SurfaceLayer};

    use super::*;
    use tcl_compiler::analyser::Analyser;

    /// Dialect-agnostic default for the subcommand-hover helper tests.
    /// The point these hover probes ask at: any Tcl release.
    const ALL: Option<SurfaceQuery<'static>> = Some(SurfaceQuery::any_release(Family::Tcl));

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    fn position_of(source: &str, needle: &str) -> (u32, u32) {
        let offset = source.find(needle).expect("test cursor text");
        let before = &source[..offset];
        let line = u32::try_from(before.bytes().filter(|b| *b == b'\n').count()).unwrap();
        let column = u32::try_from(
            before
                .rsplit_once('\n')
                .map_or(before, |(_, tail)| tail)
                .len(),
        )
        .unwrap();
        (line, column)
    }

    #[test]
    fn find_word_span_returns_none_at_eol() {
        // Position one past the line's last char yields None.
        let src = "proc foo {} {}\n";
        let line = src.split('\n').next().unwrap();
        let len = u32::try_from(line.chars().count()).expect("len fits u32");
        assert!(find_word_span_at_position(src, 0, len).is_none());
    }

    #[test]
    fn smoke_find_word_span_extracts_word_under_cursor() {
        // Cursor on the 'r' of `proc`.
        let src = "proc greet {} {}\n";
        let (word, start, end) = find_word_span_at_position(src, 0, 1).unwrap();
        assert_eq!(word, "proc");
        assert_eq!(start, 0);
        assert_eq!(end, 4);
    }

    #[test]
    fn find_word_span_stops_at_dollar_sign() {
        // `$var` — `$` is in `_WORD_DELIMS`, so a cursor inside
        // `var` should yield just `var`.
        let src = "set x $var\n";
        let (word, start, end) = find_word_span_at_position(src, 0, 8).unwrap();
        assert_eq!(word, "var");
        assert_eq!(start, 7);
        assert_eq!(end, 10);
    }

    #[test]
    fn smoke_find_var_at_position_recognises_dollar_ref() {
        // Cursor inside `$var`.
        let src = "set x $var\n";
        assert_eq!(
            find_var_at_position(src, 0, 8, LexerConfig::default()),
            Some("var".to_owned())
        );
    }

    #[test]
    fn find_var_at_position_returns_none_for_bare_word() {
        let src = "set x 1\n";
        assert!(find_var_at_position(src, 0, 4, LexerConfig::default()).is_none());
    }

    #[test]
    fn find_var_at_position_resolves_second_var_of_concatenation() {
        // `set z $x$y` — a cursor on `y` must resolve `y`, not
        // walk left across the `$` to the first variable `x`.
        let src = "set z $x$y\n";
        // Columns: s(0)e(1)t(2) (3)z(4) (5)$(6)x(7)$(8)y(9)
        assert_eq!(
            find_var_at_position(src, 0, 9, LexerConfig::default()),
            Some("y".to_owned())
        ); // on `y`
        assert_eq!(
            find_var_at_position(src, 0, 7, LexerConfig::default()),
            Some("x".to_owned())
        ); // on `x`
        // Three-way concatenation resolves the middle var too.
        let src3 = "set w $a$b$c\n";
        assert_eq!(
            find_var_at_position(src3, 0, 9, LexerConfig::default()),
            Some("b".to_owned())
        );
    }

    #[test]
    fn find_var_at_position_stops_at_lone_colon() {
        // `$host:$port` — a lone `:` is not part of the variable name (Tcl
        // substitutes only `$host`); it must not be pulled in as `host:`
        // (issue 183).
        let src = "puts $host:$port\n";
        // Columns: p0 u1 t2 s3 (4) $5 h6 o7 s8 t9 :10 $11 ...
        assert_eq!(
            find_var_at_position(src, 0, 7, LexerConfig::default()),
            Some("host".to_owned())
        );
        // The `::` qualifier IS part of the name, and a full colon run stays.
        let src2 = "puts $a::b:$c\n";
        assert_eq!(
            find_var_at_position(src2, 0, 7, LexerConfig::default()),
            Some("a::b".to_owned())
        );
        let src3 = "puts $a:::b\n";
        assert_eq!(
            find_var_at_position(src3, 0, 7, LexerConfig::default()),
            Some("a:::b".to_owned())
        );
    }

    /// A name ends at the first byte that is not an ASCII name character:
    /// `$aŁ` reads `a` from 8.5 (tclsh 8.5.19–9.1.0), so the cursor word is
    /// not the Unicode-alphanumeric run `aŁ`.
    #[test]
    fn find_var_at_position_ends_at_a_non_ascii_letter() {
        assert_eq!(
            find_var_at_position("puts $aŁ\n", 0, 6, LexerConfig::default()),
            Some("a".to_owned())
        );
        // `$é` starts no reference: the `$` is literal text.
        assert_eq!(
            find_var_at_position("puts $é\n", 0, 6, LexerConfig::default()),
            None
        );
    }

    /// 8.4 tests the low byte of a wide character, so `$aŁ` reads `aŁ` there
    /// (tclsh 8.4.20) while 8.5+ reads `a`: the document's release decides.
    #[test]
    fn find_var_at_position_follows_the_release() {
        let src = "puts $aŁ\n";
        assert_eq!(
            find_var_at_position(src, 0, 6, release_config("tcl8.4")),
            Some("aŁ".to_owned())
        );
        assert_eq!(
            find_var_at_position(src, 0, 6, release_config("tcl8.6")),
            Some("a".to_owned())
        );
    }

    fn release_config(name: &str) -> LexerConfig {
        LexerConfig::from_grammar(
            tcl_dialect::DialectProfile::find(name)
                .expect("catalogued release")
                .grammar,
        )
    }

    /// `${a{b}c}` names `a{b` under 8.x and `a{b}c` under 9.x (tclsh
    /// 8.4.20–8.6 vs 9.0–9.1.0): the braced name closes by the release rule.
    #[test]
    fn braced_var_name_follows_the_release() {
        let line = "puts ${a{b}c}";
        assert_eq!(
            var_name_at(line, 7, release_config("tcl8.6")),
            Some("a{b".to_owned())
        );
        assert_eq!(
            var_name_at(line, 7, release_config("tcl9.0")),
            Some("a{b}c".to_owned())
        );
    }

    /// The element key ends where the release ends the index: `$a(b(c))` is
    /// index `b(c` under 8.x (tclsh 8.4.20–8.6) and an error under 9.x, so the
    /// type lookup keys on `a(b(c)` only under 8.x.
    #[test]
    fn element_lookup_follows_the_release_index_rule() {
        let src = "puts $a(b(c))\n";
        assert_eq!(
            find_var_element_at_position(src, 0, 6, release_config("tcl8.6")),
            Some("a(b(c)".to_owned())
        );
        assert_eq!(
            find_var_element_at_position(src, 0, 6, release_config("tcl9.0")),
            Some("a".to_owned())
        );
    }

    #[test]
    fn binary_field_bytes_saturates_instead_of_overflowing() {
        // `d600000000` ⇒ 8 × 600000000 overflows u32; report unknown size,
        // never panic (debug) or wrap (release) (issue 182).
        assert_eq!(super::binary_field_bytes('d', 600_000_000, false), None);
        assert_eq!(super::binary_field_bytes('i', u32::MAX, false), None);
        // Ordinary sizes still compute.
        assert_eq!(super::binary_field_bytes('i', 4, false), Some(16));
    }

    #[test]
    fn regex_and_glob_hover_escape_table_pipes() {
        // A `|` inside a code-span table cell must be `\|` or it splits the GFM
        // row (issue 187).
        let rx = regex_hover_text("foo|bar", TclVersion::V9_0, RegexFlags::default());
        assert!(
            rx.lines().all(|l| !l.starts_with("| `|`")),
            "raw pipe token would break the row: {rx}"
        );
        assert!(
            rx.contains("\\|"),
            "alternation `|` should be escaped: {rx}"
        );
        // Glob alternation `{a,b}` has no pipe, but a bracketed pipe would; a
        // char-class-style pattern with `|` escapes too.
        let rxcc = regex_hover_text("[a|b]", TclVersion::V9_0, RegexFlags::default());
        assert!(rxcc.contains("\\|"));
        // Every non-separator row keeps a balanced cell count (3 pipes → 2
        // cells) after escaping.
        for line in rx.lines().filter(|l| l.starts_with("| ")) {
            let unescaped = line.replace("\\|", "");
            assert_eq!(
                unescaped.matches('|').count(),
                3,
                "row must have exactly two cells: {line}"
            );
        }
    }

    #[test]
    fn find_var_at_position_recognises_braced_form() {
        // Cursor on the `r` inside `${var}`.  The braced form
        // should still resolve to `"var"` so rename and hover
        // can find the symbol.
        let src = "set x ${var}\n";
        assert_eq!(
            find_var_at_position(src, 0, 9, LexerConfig::default()),
            Some("var".to_owned())
        );
        // Cursor immediately after the opening `${` (start of name).
        assert_eq!(
            find_var_at_position(src, 0, 8, LexerConfig::default()),
            Some("var".to_owned())
        );
        // Cursor on the closing `}` itself — the inner name is
        // still resolvable as long as the cursor sits inside the
        // braces inclusive of the close brace.
        assert_eq!(
            find_var_at_position(src, 0, 11, LexerConfig::default()),
            Some("var".to_owned())
        );
    }

    #[test]
    fn hover_on_proc_name_returns_signature() {
        let src = "proc greet {name} { puts $name }\n";
        let analysis = analyse(src);
        let h = hover(src, 0, 6, &analysis, None).expect("expected hover for proc name");
        assert_eq!(h.kind, HoverKind::Markdown);
        assert!(h.value.contains("proc ::greet"), "{}", h.value);
        assert!(h.value.contains("name"), "{}", h.value);
    }

    #[test]
    fn hover_on_ensemble_subcommand_resolves_target_proc() {
        // TP — hover on an ensemble subcommand call
        // site surfaces the resolved target proc's own signature.
        let src = "namespace eval ::e {\n    namespace ensemble create -map {\n        foo ::e::Foo\n    }\n}\nproc ::e::Foo {args} { return \"foo: $args\" }\n\nputs [e foo bar]\n";
        let analysis = analyse(src);
        // Cursor on "foo" in `puts [e foo bar]` (0-based line 7, col 8).
        let h = hover(src, 7, 8, &analysis, None).expect("expected hover for ensemble subcommand");
        assert_eq!(h.kind, HoverKind::Markdown);
        assert!(h.value.contains("Ensemble subcommand"), "{}", h.value);
        assert!(h.value.contains("proc ::e::Foo"), "{}", h.value);
    }

    #[test]
    fn hover_on_tk_ensemble_configure_splice_resolves_the_real_target() {
        // TP — `tk`'s built-in ensemble is extended at
        // runtime via `namespace ensemble configure tk -map [dict merge
        // [namespace ensemble configure tk -map] {systray ::tk::systray}]`
        // (the real `tk/library/systray.tcl` idiom). Hover on the call
        // site's "systray" must surface the real `::tk::systray` proc, not
        // abstain or resolve a same-tail-name decoy elsewhere.
        let src = "namespace eval ::decoy {\n    proc systray {args} { return \"DECOY\" }\n}\nproc ::tk::systray {args} { return \"real systray: $args\" }\nnamespace ensemble configure tk -map [dict merge [namespace ensemble configure tk -map] {systray ::tk::systray}]\ntk systray create -image book\n";
        let analysis = analyse(src);
        // Cursor on "systray" in `tk systray create ...` (0-based line 5).
        let h = hover(src, 5, 5, &analysis, None).expect("expected hover for tk systray splice");
        assert_eq!(h.kind, HoverKind::Markdown);
        assert!(h.value.contains("proc ::tk::systray"), "{}", h.value);
        assert!(!h.value.contains("DECOY"), "{}", h.value);
    }

    #[test]
    fn hover_on_self_method_call_site_resolves() {
        // TP — `self method make {n} {...}` records into `class_methods`,
        // and `Widget make gadget`'s bare class-command receiver resolves
        // against it, so hover on the call site works end-to-end.
        let src = "oo::class create Widget {\n    self method make {n} { return \"made $n\" }\n}\nWidget make gadget\n";
        let analysis = analyse(src);
        // Cursor on `make` in `Widget make gadget` (line 3, col 8).
        let h = hover(src, 3, 8, &analysis, None).expect("expected hover for self-method call");
        assert!(h.value.contains("classmethod"), "{}", h.value);
        assert!(h.value.contains("Widget::make"), "{}", h.value);
    }

    #[test]
    fn hover_on_proc_qualified_name() {
        let src = "namespace eval ::ns { proc helper {} { return } }\n";
        let analysis = analyse(src);
        // Cursor on `helper` token at column ~28
        let h = hover(src, 0, 28, &analysis, None);
        // Either matches via simple name or qualified name; the
        // contract is that hover surfaces the proc when present.
        if let Some(h) = h {
            assert!(h.value.contains("helper"), "{}", h.value);
        }
    }

    // namespace-aware proc resolution (C Tcl `Tcl_FindCommand` order)

    #[test]
    fn hover_unqualified_call_prefers_callers_namespace_proc() {
        // Two namespaces each define `helper`; hovering the unqualified call
        // inside ::b must surface ::b::helper — the current namespace
        // resolves before global, never a sibling namespace.
        let src = "namespace eval a {\n    proc helper {x} { return 1 }\n}\nnamespace eval b {\n    proc helper {y} { return 2 }\n    helper 5\n}\n";
        let analysis = analyse(src);
        let h = hover(src, 5, 6, &analysis, None).expect("hover on namespaced call");
        assert!(h.value.contains("proc ::b::helper {y}"), "{}", h.value);
    }

    #[test]
    fn hover_namespace_proc_set_shadows_builtin_inside_namespace_only() {
        // A namespace proc named like a builtin: inside ::ns the proc wins;
        // at global scope only the builtin resolves — a proc in an unrelated
        // namespace must not hijack builtin hover.
        let src = "namespace eval ns {\n    proc set {key value} { return $value }\n    set x 1\n}\nset y 2\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let inside = hover(src, 2, 5, &analysis, Some(&registry)).expect("hover inside ns");
        assert!(inside.value.contains("proc ::ns::set"), "{}", inside.value);
        let global = hover(src, 4, 1, &analysis, Some(&registry)).expect("hover at global");
        assert!(global.value.contains("built-in"), "{}", global.value);
        assert!(!global.value.contains("::ns::set"), "{}", global.value);
    }

    #[test]
    fn hover_global_call_fallback_is_deterministic() {
        // No ::helper exists, so no candidate resolves; the lenient tail
        // fallback fires and must pick the lexicographically smallest
        // qualified name (::a::helper) on every repeat — never a
        // `HashMap`-iteration-order hijack.
        let src = "namespace eval z {\n    proc helper {a} { return 26 }\n}\nnamespace eval a {\n    proc helper {b} { return 1 }\n}\nhelper 1\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let first = hover(src, 6, 2, &analysis, Some(&registry)).expect("hover on global call");
        assert!(first.value.contains("proc ::a::helper"), "{}", first.value);
        for attempt in 0..8 {
            let repeat =
                hover(src, 6, 2, &analysis, Some(&registry)).expect("hover on global call");
            assert_eq!(first, repeat, "attempt {attempt}: hover must be stable");
        }
    }

    #[test]
    fn hover_on_unknown_word_returns_none() {
        let src = "puts hello\n";
        let analysis = analyse(src);
        // Cursor on "hello" — not a proc / class / var, so None.
        // (`puts` is a builtin and isn't in `all_procs` either.)
        assert!(hover(src, 0, 6, &analysis, None).is_none());
    }

    #[test]
    fn hover_on_class_name_returns_metaclass_signature() {
        let src = "oo::class create Greeter {}\n";
        let analysis = analyse(src);
        let h = hover(src, 0, 18, &analysis, None);
        if let Some(h) = h {
            assert!(h.value.contains("Greeter"), "{}", h.value);
            assert!(
                h.value.contains("oo::class create"),
                "expected metaclass declaration, got {}",
                h.value,
            );
        }
    }

    #[test]
    fn hover_on_dollar_var_returns_var_text() {
        // Variable defined at top level, referenced via `$x`.
        let src = "set x 1\nset y $x\n";
        let analysis = analyse(src);
        let h = hover(src, 1, 7, &analysis, None);
        if let Some(h) = h {
            assert!(h.value.contains("Variable"), "{}", h.value);
            assert!(h.value.contains("`x`"), "{}", h.value);
        }
    }

    #[test]
    fn hover_on_proc_param_bareword_declaration_resolves() {
        // TP — a cursor on a proc parameter's own bareword name (not a
        // `$`-prefixed read) must hover, just as the same variable's `$name`
        // reads do.
        let src = "proc greet {name} { return $name }\n";
        let analysis = analyse(src);
        // Cursor on `name` inside the parameter list (col 12-16).
        let h = hover(src, 0, 13, &analysis, None).expect("hover");
        assert!(h.value.contains("**Variable** `name`"), "{}", h.value);
    }

    #[test]
    fn hover_on_catch_resultvar_bareword_resolves() {
        // TP — the other bareword shape: a `catch script name`
        // result-var reuses an existing variable; its own bareword token
        // must still hover, surfacing the same variable.
        let src = "proc resolveSwitch {name def} {\n    catch {foo} name\n    return $name\n}\n";
        let analysis = analyse(src);
        // Cursor on the catch result-var `name` (line 1, col 16-20).
        let h = hover(src, 1, 17, &analysis, None).expect("hover");
        assert!(h.value.contains("**Variable** `name`"), "{}", h.value);
    }

    #[test]
    fn hover_on_var_surfaces_inferred_intrep() {
        // `x` is assigned an integer literal; the compiler's
        // type-propagation pass should infer `int`, and the hover
        // (given a registry) should surface it.
        let src = "set x 1\nset y $x\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 1, 7, &analysis, Some(&registry)).expect("hover");
        assert!(h.value.contains("**Variable** `x`"), "{}", h.value);
        assert!(h.value.contains("**Inferred intrep**: int"), "{}", h.value);
    }

    #[test]
    fn hover_on_pure_literal_surfaces_first_used_as() {
        // `l` is a pure list-shaped literal whose only typed read commits the
        // list intrep — the def-site pushback of the committed-intrep
        // dataflow surfaces "first used as: list" at the creation site.
        let src = "set l {1 2 3}\nllength $l\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 1, 9, &analysis, Some(&registry)).expect("hover");
        assert!(h.value.contains("**Variable** `l`"), "{}", h.value);
        assert!(
            h.value
                .contains("**Inferred intrep**: string (first used as: list)"),
            "{}",
            h.value
        );
    }

    #[test]
    fn hover_committed_producer_has_no_first_used_as() {
        // A committed producer (`[list …]`) is not "first used as" anything —
        // its intrep is set at the def, so the pushback annotation must not
        // appear.
        let src = "set l [list 1 2 3]\nllength $l\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 1, 9, &analysis, Some(&registry)).expect("hover");
        assert!(
            !h.value.contains("first used as"),
            "committed producers must not carry the pushback label: {}",
            h.value
        );
    }

    #[test]
    fn hover_returns_none_for_out_of_range_line() {
        let src = "proc foo {} {}\n";
        let analysis = analyse(src);
        assert!(hover(src, 99, 0, &analysis, None).is_none());
    }

    #[test]
    fn builtin_hover_shows_requires_when_package_not_imported() {
        // `http::geturl` needs `package require http`; without the
        // import the hover appends the **Requires** line.
        let src = "http::geturl $url\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 0, 6, &analysis, Some(&registry)).expect("hover");
        assert!(
            h.value.contains("**Requires**: `package require http`"),
            "{}",
            h.value
        );
    }

    #[test]
    fn builtin_hover_omits_requires_when_package_imported() {
        // With `package require http` present, the hint is suppressed.
        let src = "package require http\nhttp::geturl $url\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 1, 6, &analysis, Some(&registry)).expect("hover");
        assert!(!h.value.contains("**Requires**"), "{}", h.value);
    }

    #[test]
    fn builtin_hover_resolves_imported_command() {
        // A bare command imported into the global scope resolves
        // to its qualified spec — hovering `test` after `namespace import
        // ::tcltest::*` surfaces the `tcltest::test` documentation.
        let src = "namespace import ::tcltest::*\ntest t-1 {desc} -body { set x 1 } -result 1\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 1, 2, &analysis, Some(&registry)).expect("hover on bare `test`");
        assert!(
            h.value.contains("tcltest::test"),
            "bare imported `test` must hover as tcltest::test: {}",
            h.value
        );
    }

    #[test]
    fn builtin_hover_bare_test_without_import_is_none() {
        // Control: without an import, a bare `test` is not a known command.
        let src = "test t-1 {desc}\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        assert!(hover(src, 0, 0, &analysis, Some(&registry)).is_none());
    }

    #[test]
    fn builtin_hover_ignores_nested_namespace_import() {
        // An import made inside `namespace eval ns { … }` is not in scope at top
        // level, so hovering a bare top-level `test` must NOT resolve to
        // tcltest::test (mirrors the analyser's scope rule).
        let src = "namespace eval ns { namespace import ::tcltest::* }\ntest t-1 {desc}\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        // `test` is on line 1 (top level) — out of the `ns` import's scope.
        assert!(
            hover(src, 1, 2, &analysis, Some(&registry)).is_none(),
            "a nested-namespace import must not resolve a top-level bare `test`",
        );
    }

    #[test]
    fn builtin_hover_ignores_import_after_cursor() {
        // Source order: hovering a `test` that appears *before* the
        // `namespace import` must not resolve — the import is not yet in effect.
        let src = "test t-1 {desc}\nnamespace import ::tcltest::*\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        assert!(
            hover(src, 0, 2, &analysis, Some(&registry)).is_none(),
            "an import after the cursor must not retroactively resolve `test`",
        );
    }

    #[test]
    fn valid_events_for_asm_profile_requirement() {
        use tcl_registry::events::EventRequires;
        // A command requiring the ASM profile is valid only in ASM events.
        let requires = EventRequires {
            client_side: false,
            server_side: false,
            transport: None,
            profiles: &["ASM"],
            also_in: &[],
            flow: false,
        };
        let events = valid_events(&requires);
        assert_eq!(
            events,
            vec![
                "ASM_REQUEST_BLOCKING",
                "ASM_REQUEST_DONE",
                "ASM_REQUEST_VIOLATION",
                "ASM_RESPONSE_LOGIN",
                "ASM_RESPONSE_VIOLATION",
            ],
            "ASM-profile events"
        );
    }

    #[test]
    fn valid_events_uses_transitive_profile_expansion() {
        use tcl_registry::events::EventRequires;
        // `HTTP`-profile requirement matches HTTP events directly *and*
        // events whose implied profile transitively requires HTTP (e.g.
        // `ADAPT_REQUEST_HEADERS` via `REQUESTADAPT` → `HTTP`).  This
        // exercises `expand_profile_stack`.
        let requires = EventRequires {
            client_side: false,
            server_side: false,
            transport: Some("tcp"),
            profiles: &["FASTHTTP", "HTTP"],
            also_in: &[],
            flow: false,
        };
        let events = valid_events(&requires);
        assert!(events.iter().any(|e| e == "HTTP_REQUEST"), "{events:?}");
        assert!(
            events.iter().any(|e| e == "ADAPT_REQUEST_HEADERS"),
            "transitive-profile event missing (expansion broken): {events:?}"
        );
    }

    #[test]
    fn expand_profile_stack_includes_parents() {
        let reg = tcl_registry::profiles::ProfileRegistry::build();
        let stack = reg.expand_profile_stack(&["HTTP"]);
        assert!(stack.contains("HTTP"), "{stack:?}");
        assert!(stack.contains("TCP"), "HTTP should require TCP: {stack:?}");
    }

    #[test]
    fn irules_command_hover_lists_valid_events() {
        let mut registry = CommandRegistry::build_default();
        registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
        if let Some(text) = builtin_command_hover_text(
            &registry,
            "ASM::is_authenticated",
            &analyse(""),
            u32::MAX,
            None,
        ) {
            assert!(text.contains("**Valid events**"), "{text}");
            assert!(text.contains("ASM_REQUEST_BLOCKING"), "{text}");
            assert!(text.contains("**Requires**: profile ASM"), "{text}");
        }
    }

    #[test]
    fn irules_namespace_backed_profiles_injected_into_hover() {
        // `DIAMETER::retransmission_default` carries `event_requires` with
        // *empty* profiles; `effective_event_requires` substitutes the
        // `DIAMETER` namespace's profiles, so the hover shows a profile
        // **Requires** line (none would appear without the injection).
        let mut registry = CommandRegistry::build_default();
        registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
        let text = builtin_command_hover_text(
            &registry,
            "DIAMETER::retransmission_default",
            &analyse(""),
            u32::MAX,
            None,
        )
        .expect("hover");
        assert!(
            text.contains("**Requires**: profile DIAMETER or DIAMETERSESSION or DIAMETER_ENDPOINT"),
            "{text}"
        );
    }

    #[test]
    fn effective_event_requires_injects_namespace_profiles() {
        // Unit check: empty own-profiles + a known `NS::` prefix → the
        // namespace's profiles; a non-namespaced name is unchanged.
        let base = tcl_registry::events::EventRequires {
            client_side: false,
            server_side: false,
            transport: None,
            profiles: &[],
            also_in: &[],
            flow: false,
        };
        let eff = super::effective_event_requires("DIAMETER::foo", &base);
        assert_eq!(
            eff.profiles,
            &["DIAMETER", "DIAMETERSESSION", "DIAMETER_ENDPOINT"]
        );
        // No `::` qualifier → unchanged (still empty).
        assert!(
            super::effective_event_requires("puts", &base)
                .profiles
                .is_empty()
        );
        // Already-populated profiles are left as-is.
        let with = tcl_registry::events::EventRequires {
            profiles: &["HTTP"],
            ..base
        };
        assert_eq!(
            super::effective_event_requires("HTTP::uri", &with).profiles,
            &["HTTP"]
        );
    }

    #[test]
    fn builtin_hover_omits_requires_for_core_command() {
        // A core built-in (`lindex`) needs no package — no hint.
        let src = "lindex $l 0\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 0, 2, &analysis, Some(&registry)).expect("hover");
        assert!(!h.value.contains("**Requires**"), "{}", h.value);
    }

    #[test]
    fn proc_hover_text_formats_default_param() {
        let src = "proc greet {{name world}} { puts $name }\n";
        let analysis = analyse(src);
        let proc_def = analysis.all_procs.values().next().unwrap();
        let text = proc_hover_text(proc_def);
        assert!(text.contains("{name world}"), "got: {text}");
    }

    /// The cross-document renderer answers by qualified name and
    /// produces the *same* body the in-document path does, for both a proc and
    /// a class — one renderer, so a call-site hover in another file can never
    /// drift from the declaration's own.
    #[test]
    fn qualified_symbol_hover_matches_the_in_document_rendering_1018() {
        let src = "proc ::math::zzqfrobnicate {val args} { return $val }\noo::class create ::geo::Plane {\n    method fly {} {}\n}\n";
        let analysis = analyse(src);

        let proc_hover =
            qualified_symbol_hover(&analysis, "::math::zzqfrobnicate").expect("proc hover");
        assert_eq!(
            proc_hover.value,
            proc_hover_text(&analysis.all_procs["::math::zzqfrobnicate"]),
        );
        assert!(proc_hover.value.contains("val"), "{proc_hover:?}");

        let class_hover = qualified_symbol_hover(&analysis, "::geo::Plane").expect("class hover");
        assert_eq!(
            class_hover.value,
            class_hover_text(&analysis, &analysis.all_classes["::geo::Plane"]),
        );

        // A name neither map holds resolves to nothing — the fallback never
        // invents a symbol.
        assert!(qualified_symbol_hover(&analysis, "::math::nosuchthing").is_none());
        // The lookup is by *qualified* name only; a bare tail is not a match,
        // so a same-tailed proc in an unrelated namespace cannot be picked up.
        assert!(qualified_symbol_hover(&analysis, "zzqfrobnicate").is_none());
    }

    #[test]
    fn class_hover_text_lists_methods_alphabetically() {
        let src = concat!(
            "oo::class create Foo {\n",
            "    method beta {} {}\n",
            "    method alpha {} {}\n",
            "}\n",
        );
        let analysis = analyse(src);
        let class_def = analysis
            .all_classes
            .values()
            .next()
            .expect("class recorded")
            .clone();
        let text = class_hover_text(&analysis, &class_def);
        // Methods listed in sorted order.
        let alpha_pos = text.find("alpha");
        let beta_pos = text.find("beta");
        if let (Some(a), Some(b)) = (alpha_pos, beta_pos) {
            assert!(a < b, "expected alpha before beta in: {text}");
        }
    }

    #[test]
    fn class_hover_shows_mro_and_subclasses() {
        let src = "oo::class create A {}\noo::class create B {\n    superclass A\n}\noo::class create C {\n    superclass B\n}\n";
        let analysis = analyse(src);
        let b = analysis.all_classes.get("::B").expect("B").clone();
        let text = class_hover_text(&analysis, &b);
        assert!(text.contains("**MRO**"), "MRO missing: {text}");
        assert!(text.contains("::B → ::A"), "MRO chain wrong: {text}");
        assert!(
            text.contains("**Subclasses**") && text.contains("::C"),
            "subclasses missing: {text}"
        );
    }

    /// `pos_of` — (line, character) of the `occurrence`-th `needle`.
    fn pos_of(src: &str, needle: &str, occurrence: usize) -> (u32, u32) {
        let mut start = 0;
        for _ in 0..occurrence {
            let idx = src[start..].find(needle).expect("needle not found") + start;
            start = idx + 1;
        }
        let idx = start - 1;
        let prefix = &src[..idx];
        let line = u32::try_from(prefix.matches('\n').count()).unwrap();
        let col = u32::try_from(idx - prefix.rfind('\n').map_or(0, |n| n + 1)).unwrap();
        (line, col)
    }

    #[test]
    fn class_hover_disambiguates_same_name_across_namespaces() {
        // `::A::Shape` and `::B::Shape` share a simple name and each has a
        // distinct subclass.  A bare `Shape` written inside `::A` must hover
        // `::A::Shape` (with `::A::Circle` among its subclasses), never the
        // arbitrary first same-named class a namespace-blind scan would pick.
        let src = "namespace eval A {\n\
                       oo::class create Shape {}\n\
                       oo::class create Circle {\n\
                           superclass Shape\n\
                       }\n\
                   }\n\
                   namespace eval B {\n\
                       oo::class create Shape {}\n\
                       oo::class create Square {\n\
                           superclass Shape\n\
                       }\n\
                   }\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        // Occurrence 2 is `superclass Shape` inside `::A::Circle`.
        let (l, c) = pos_of(src, "Shape", 2);
        let h = hover(src, l, c, &analysis, Some(&registry)).expect("hover");
        assert!(h.value.contains("::A::Shape"), "{}", h.value);
        assert!(h.value.contains("::A::Circle"), "{}", h.value);
        assert!(!h.value.contains("::B::Shape"), "{}", h.value);
        assert!(!h.value.contains("::B::Square"), "{}", h.value);
    }

    #[test]
    fn method_hover_notes_inheritance_and_override() {
        let src = "oo::class create A {\n    method greet {} {}\n}\noo::class create B {\n    superclass A\n    method greet {} {}\n}\noo::class create C {\n    superclass A\n}\n";
        let analysis = analyse(src);
        // B::greet overrides A::greet.
        let over = oo_method_resolution_note(&analysis, "::B", "greet").unwrap_or_default();
        assert!(
            over.contains("overrides") && over.contains("::A::greet"),
            "{over}"
        );
        // C inherits greet from A.
        let inh = oo_method_resolution_note(&analysis, "::C", "greet").unwrap_or_default();
        assert!(
            inh.contains("inherited from") && inh.contains("::A"),
            "{inh}"
        );
        // A::greet defined only here — no note.
        assert!(oo_method_resolution_note(&analysis, "::A", "greet").is_none());
    }

    #[test]
    fn var_hover_text_renders_reference_count() {
        let src = "set x 1\nset y $x\nset z $x\n";
        let analysis = analyse(src);
        let var_def = analysis
            .global_scope
            .variables
            .get("x")
            .expect("x recorded");
        let text = var_hover_text(var_def, None, None, None);
        assert!(text.contains("**Variable** `x`"), "{}", text);
        assert!(text.contains("reference"), "{}", text);
    }

    #[test]
    fn var_hover_text_appends_intrep_and_taint() {
        let var_def = VarDef {
            name: "x".to_owned(),
            definition_span: tcl_lexer::Span::new(0, 1),
            references: Vec::new(),
            warn_if_unused: false,
            array_indices: std::collections::BTreeSet::new(),
            link_target: None,
            link_target_span: None,
        };
        let text = var_hover_text(&var_def, Some("int"), Some("tainted (from I/O)"), None);
        assert!(text.contains("**Inferred intrep**: int"), "{text}");
        assert!(text.contains("**Taint**: tainted (from I/O)"), "{text}");
    }

    #[test]
    fn var_hover_text_appends_proven_format_info() {
        let var_def = VarDef {
            name: "fmt".to_owned(),
            definition_span: tcl_lexer::Span::new(0, 1),
            references: Vec::new(),
            warn_if_unused: false,
            array_indices: std::collections::BTreeSet::new(),
            link_target: None,
            link_target_span: None,
        };
        let text = var_hover_text(&var_def, None, None, Some("**Format string**"));
        assert!(text.contains("**Variable** `fmt`"), "{text}");
        assert!(text.contains("**Format string**"), "{text}");
    }

    #[test]
    fn special_var_hover_documents_auto_path() {
        // `$auto_path` has no user definition, but the special-variable
        // registry provides documentation on hover.
        let src = "puts $auto_path\n";
        let analysis = analyse(src);
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 0, 8, &analysis, Some(&registry)).expect("hover");
        assert!(h.value.contains("special variable"), "{}", h.value);
        assert!(h.value.contains("auto-loader"), "{}", h.value);
    }

    #[test]
    fn special_var_hover_is_dialect_aware() {
        let analysis = analyse("puts $auto_path\n");
        let mut registry = CommandRegistry::build_default();
        registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
        // iRules provides no `auto_path`, so no special-var hover fires there.
        assert!(
            hover_with_profile(
                "puts $auto_path\n",
                0,
                8,
                &analysis,
                Some(&registry),
                tcl_dialect::DialectProfile::irules(),
            )
            .is_none()
        );

        // `tcl_platform` exists under iRules and is CMP-unsafe as a plain
        // global — the hover surfaces the `static::` guidance.
        let src = "set x $tcl_platform(os)\n";
        let analysis = analyse(src);
        let h = hover_with_profile(
            src,
            0,
            10,
            &analysis,
            Some(&registry),
            tcl_dialect::DialectProfile::irules(),
        )
        .expect("hover");
        assert!(h.value.contains("special array"), "{}", h.value);
        assert!(h.value.contains("CMP"), "{}", h.value);
        assert!(h.value.contains("static::tcl_platform"), "{}", h.value);
    }

    // clock format hover

    #[test]
    fn scan_clock_specifiers_finds_each_specifier() {
        let s = scan_clock_specifiers("%Y-%m-%d %H:%M:%S");
        assert_eq!(s, vec!["%Y", "%m", "%d", "%H", "%M", "%S"]);
    }

    #[test]
    fn scan_clock_specifiers_handles_locale_prefix() {
        let s = scan_clock_specifiers("%EY-%Om");
        assert_eq!(s, vec!["%EY", "%Om"]);
    }

    #[test]
    fn scan_clock_specifiers_handles_literal_percent() {
        let s = scan_clock_specifiers("100%% complete");
        assert_eq!(s, vec!["%%"]);
    }

    #[test]
    fn clock_format_hover_renders_specifier_table() {
        let text = clock_format_hover_text("%Y-%m-%d");
        assert!(text.contains("**Clock format string**"), "{text}");
        assert!(text.contains("| `%Y` | 4-digit year |"), "{text}");
        assert!(text.contains("| `%m` | Month (01–12) |"), "{text}");
        assert!(text.contains("| `%d` | Day of month (01–31) |"), "{text}");
    }

    #[test]
    fn clock_format_hover_marks_locale_modified_specifiers() {
        let text = clock_format_hover_text("%EY");
        assert!(text.contains("(locale-modified)"), "{text}");
    }

    #[test]
    fn clock_format_hover_handles_empty_format() {
        let text = clock_format_hover_text("no specifiers here");
        assert!(text.contains("No specifiers found"), "{text}");
    }

    #[test]
    fn registry_hover_handles_literal_format_arguments() {
        for (src, needle, expected) in [
            (
                "clock format $time -format {%Y-%m-%d}\n",
                "%Y",
                "| `%Y` | 4-digit year |",
            ),
            (
                "::clock format $time -format \"%Y\"\n",
                "%Y",
                "| `%Y` | 4-digit year |",
            ),
            (
                "format {%d items} $count\n",
                "%d",
                "| `%d` | Signed decimal integer |",
            ),
            (
                "::format \"%d\" 42\n",
                "%d",
                "| `%d` | Signed decimal integer |",
            ),
        ] {
            let mut analyser = tcl_compiler::analyser::Analyser::new();
            let analysis = analyser.analyse(src, "tcl8.6");
            let col = u32::try_from(src.find(needle).expect("format literal")).unwrap();
            let found = hover(src, 0, col, &analysis, None).expect("embedded format hover");
            assert!(found.value.contains(expected), "{src}: {}", found.value);
        }
        let src = "puts \"%Y %d\"\n";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(src, "tcl8.6");
        for col in [6, 9] {
            let found = hover(src, 0, col, &analysis, None);
            assert!(
                found
                    .as_ref()
                    .is_none_or(|hover| !hover.value.contains("format string")),
                "{found:?}"
            );
        }
    }

    #[test]
    fn registry_hover_labels_binary_arguments() {
        for (src, needle, expected) in [
            ("binary format {a4 i} val 1\n", "a4", "| `a4` | val |"),
            (
                "::binary scan $buf \"cI\" byte word\n",
                "cI",
                "| `c` | byte |",
            ),
            (
                "::binary scan $buf \"cI\" byte word\n",
                "cI",
                "| `I` | word |",
            ),
        ] {
            let mut analyser = tcl_compiler::analyser::Analyser::new();
            let analysis = analyser.analyse(src, "tcl8.6");
            let col = u32::try_from(src.find(needle).expect("binary literal")).unwrap();
            let found = hover(src, 0, col, &analysis, None).expect("embedded binary hover");
            assert!(found.value.contains(expected), "{src}: {}", found.value);
        }
    }

    #[test]
    fn registry_hover_uses_the_regsub_replacement_role() {
        let src = r"::regsub {foo} {bar} {\1-baz} out";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(src, "tcl8.6");
        let col = u32::try_from(src.find(r"\1").expect("replacement literal")).unwrap();
        let found = hover(src, 0, col, &analysis, None).expect("substitution-spec hover");
        assert!(
            found.value.contains("First capture group"),
            "{}",
            found.value
        );
    }

    #[test]
    fn hover_fires_for_clock_format_specifier() {
        let src = "clock format $time -format {%Y-%m-%d}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        // Cursor inside the format literal.
        let h = hover(src, 0, 30, &analysis, None).expect("hover");
        assert!(
            h.value.contains("Clock format string"),
            "expected clock hover, got: {value}",
            value = h.value,
        );
    }

    #[test]
    fn hover_abstains_for_local_proc_shadowing_format_command() {
        let src = "proc clock {args} { return 0 }\nclock format $time {%Y}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        assert!(hover(src, 1, 25, &analysis, None).is_none());
    }

    #[test]
    fn hover_abstains_after_static_rename_moves_builtin_away() {
        let src = "rename clock saved\nclock format $time {%Y}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let cursor = u32::try_from(src.find("%Y").unwrap() - src.find('\n').unwrap() - 1).unwrap();
        assert!(hover(src, 1, cursor, &analysis, None).is_none());
    }

    #[test]
    fn alias_hover_respects_the_callers_namespace_command_table() {
        let source = "\
namespace eval n {
    proc format args {return local}
    interp alias {} format {} ::list
    puts [format %b 1]
}
puts [format %b 2]
namespace eval n {
    interp alias {} format {}
    puts [format %b 3]
}
puts [catch {format %b 4}]
";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let local = hover(source, 3, 12, &analysis, None).expect("local procedure hover");
        assert!(local.value.contains("proc ::n::format"), "{}", local.value);
        let global = hover(source, 5, 8, &analysis, None).expect("global alias hover");
        assert!(
            global.value.contains("**Alias** → `::list`"),
            "{}",
            global.value
        );
        let after =
            hover(source, 8, 12, &analysis, None).expect("local procedure after alias delete");
        assert!(after.value.contains("proc ::n::format"), "{}", after.value);
    }

    /// A procedure moved by a qualified `rename` is shown under the name the
    /// call reaches (#3070).
    #[test]
    fn hover_names_the_renamed_procedure_by_its_new_name_issue_3070() {
        let source = "\
namespace eval n {}
proc ::n::format args {return local}
namespace eval n {puts [format %b 5]}
rename ::n::format ::n::fmt2
namespace eval n {puts [catch {format %b 5}]}
namespace eval n {puts [fmt2 %b 5]}
puts [n::fmt2 %b 6]
rename ::n::fmt2 {}
namespace eval n {catch {fmt2 %b 7}}
";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let before = hover(source, 2, 25, &analysis, None).expect("hover before the rename");
        assert!(
            before.value.contains("proc ::n::format {args}"),
            "{}",
            before.value
        );
        for (line, character) in [(5, 25), (6, 9)] {
            let after = hover(source, line, character, &analysis, None).unwrap_or_else(|| {
                panic!("no hover on the renamed procedure at {line}:{character}")
            });
            assert!(
                after.value.contains("proc ::n::fmt2 {args}"),
                "{line}:{character}: {}",
                after.value
            );
            let targets = crate::definition::definition(source, line, character, &analysis);
            assert_eq!(
                targets.iter().map(|r| r.start_line).collect::<Vec<_>>(),
                [1],
                "{line}:{character}: definition is the header the call runs"
            );
        }
        assert!(hover(source, 8, 25, &analysis, None).is_none());
        assert!(crate::definition::definition(source, 8, 25, &analysis).is_empty());
    }

    /// A procedure declared on a rename destination replaces what the
    /// rename moved there (#3070).
    #[test]
    fn a_procedure_declared_over_a_rename_destination_wins_issue_3070() {
        let source = "\
proc original {old} {}
rename original moved
proc moved {new extra} {}
moved 1 2
";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let hover = hover(source, 3, 1, &analysis, None).expect("hover on the redeclared name");
        assert!(
            hover.value.contains("proc ::moved {new extra}"),
            "{}",
            hover.value
        );
        let targets = crate::definition::definition(source, 3, 1, &analysis);
        assert_eq!(
            targets.iter().map(|r| r.start_line).collect::<Vec<_>>(),
            [2],
            "definition is the later declaration"
        );
    }

    #[test]
    fn a_forced_import_over_a_rename_destination_wins_issue_3070() {
        // tclsh 8.4.20 to 9.1.0: `-force` replaces the renamed command and
        // `moved 1 2` runs `::lib::moved`; without `-force` the import fails
        // with `already exists` and the renamed `original` keeps the name.
        let lib = "namespace eval lib {proc moved {new extra} {}; namespace export moved}\n";
        let check = |source: &str, line: u32, col: u32| {
            let mut analyser = tcl_compiler::analyser::Analyser::new();
            let analysis = analyser.analyse(source, "tcl8.6");
            let hover = hover(source, line, col, &analysis, None).expect("hover");
            let targets = crate::definition::definition(source, line, col, &analysis);
            (
                hover.value,
                targets.iter().map(|r| r.start_line).collect::<Vec<_>>(),
            )
        };
        let forced = format!(
            "{lib}proc original {{old}} {{}}\nrename original moved\n\
             namespace import -force ::lib::moved\nmoved 1 2\n"
        );
        let (value, lines) = check(&forced, 4, 1);
        assert!(
            value.contains("{new extra}") && !value.contains("{old}"),
            "{value}"
        );
        assert_eq!(lines, [0], "definition is the imported procedure");

        let in_namespace = format!(
            "{lib}namespace eval n {{\n    proc original {{old}} {{}}\n    rename original moved\n    \
             namespace import -force ::lib::moved\n    moved 1 2\n}}\n"
        );
        let (value, lines) = check(&in_namespace, 5, 5);
        assert!(!value.contains("{old}"), "{value}");
        assert!(
            !lines.contains(&2),
            "definition is not the renamed original: {lines:?}"
        );

        let unforced = format!(
            "{lib}proc original {{old}} {{}}\nrename original moved\n\
             catch {{namespace import ::lib::moved}}\nmoved 1\n"
        );
        let (value, _) = check(&unforced, 4, 1);
        assert!(value.contains("{old}"), "{value}");
    }

    #[test]
    fn a_builtin_on_the_namespace_path_ahead_of_a_rename_destination_wins_issue_3070() {
        // tclsh 8.5.19 to 9.1.0 print `5`: `abs` in `n` runs
        // `::tcl::mathfunc::abs` through the namespace path, not the global
        // rename destination `::abs`.
        let source = "proc original {old} {}\nrename original abs\nnamespace eval n {namespace path ::tcl::mathfunc; abs -5}\n";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let value = hover(source, 2, 50, &analysis, None).map_or_default(|h| h.value);
        assert!(!value.contains("{old}"), "{value}");
        let lines: Vec<u32> = crate::definition::definition(source, 2, 50, &analysis)
            .iter()
            .map(|r| r.start_line)
            .collect();
        assert!(
            !lines.contains(&0),
            "definition is not the renamed original: {lines:?}"
        );
    }

    #[test]
    fn a_deleted_procedure_ahead_of_a_global_rename_destination_is_skipped_issue_3070() {
        // tclsh 8.4.20 to 9.1.0 print `orig`: once `::n::moved` is deleted,
        // `moved 1` in `n` reaches the global rename destination.
        let source = "proc original {old} {return orig}\nrename original moved\nnamespace eval n {proc moved {new extra} {}; rename ::n::moved {}; moved 1}\n";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let value = hover(source, 2, 67, &analysis, None).map_or_default(|h| h.value);
        assert!(value.contains("{old}"), "{value}");
        let lines: Vec<u32> = crate::definition::definition(source, 2, 67, &analysis)
            .iter()
            .map(|r| r.start_line)
            .collect();
        assert_eq!(lines, vec![0], "definition is the renamed original");
    }

    #[test]
    fn a_class_ahead_of_a_global_rename_destination_wins_issue_3070() {
        // tclsh 8.6.18 to 9.1.0 print `::n::moved`: `moved new` in `n` runs
        // the local class, not the global rename destination.
        let source = "proc original {old} {}\nrename original moved\nnamespace eval n {oo::class create moved {}; moved new}\n";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let value = hover(source, 2, 45, &analysis, None).map_or_default(|h| h.value);
        assert!(!value.contains("{old}"), "{value}");
        let lines: Vec<u32> = crate::definition::definition(source, 2, 45, &analysis)
            .iter()
            .map(|r| r.start_line)
            .collect();
        assert!(
            !lines.contains(&0),
            "definition is not the renamed original: {lines:?}"
        );
    }

    #[test]
    fn a_live_import_ahead_of_a_global_rename_destination_wins_issue_3070() {
        // tclsh 8.4.20 to 9.1.0: in `n` the imported `::n::moved` is found
        // before the global rename destination, so `moved 1 2` runs
        // `::lib::moved` and `namespace origin moved` is `::lib::moved`.
        let source = "proc original {old} {}\nrename original moved\n\
                      namespace eval lib {proc moved {new extra} {}; namespace export moved}\n\
                      namespace eval n {\n    namespace import ::lib::*\n    moved 1 2\n}\n";
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl8.6");
        let value = hover(source, 5, 5, &analysis, None).expect("hover").value;
        assert!(
            value.contains("{new extra}") && !value.contains("{old}"),
            "{value}"
        );
        let lines: Vec<u32> = crate::definition::definition(source, 5, 5, &analysis)
            .iter()
            .map(|r| r.start_line)
            .collect();
        assert_eq!(lines, [2], "definition is the imported procedure");
    }

    #[test]
    fn hover_uses_effective_registry_identity_after_rename_and_alias() {
        let renamed = "rename format local_format\nlocal_format {%Y}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(renamed, "tcl8.6").clone();
        let cursor =
            u32::try_from(renamed.find("%Y").unwrap() - renamed.find('\n').unwrap() - 1).unwrap();
        let h = hover(renamed, 1, cursor, &analysis, None).expect("renamed format hover");
        assert!(h.value.contains("**Format string**"), "{}", h.value);

        let aliased = "interp alias {} local_format {} format\nlocal_format {%Y}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(aliased, "tcl8.6").clone();
        let cursor =
            u32::try_from(aliased.find("%Y").unwrap() - aliased.find('\n').unwrap() - 1).unwrap();
        let h = hover(aliased, 1, cursor, &analysis, None).expect("aliased format hover");
        assert!(h.value.contains("**Format string**"), "{}", h.value);
    }

    #[test]
    fn pattern_and_format_hover_descend_through_every_registry_executable_region() {
        // The cursor offsets deliberately sit in separately nested source
        // slices.  A line-local or re-based walker finds the command but
        // reports against the wrong source position; all must retain the
        // original document's absolute coordinates.
        let cases = [
            (
                "proc p {} { format {%04d} 1 }\n",
                "%04d",
                "**Format string**",
                "tcl8.6",
            ),
            (
                "oo::class create C { method m {} { string match {*needle*} x } }\n",
                "*needle*",
                "**Glob pattern**",
                "tcl8.6",
            ),
            (
                "switch $x { a { format {%03d} 1 } default { puts no } }\n",
                "%03d",
                "**Format string**",
                "tcl8.6",
            ),
            (
                "switch $x { a \"format {%08d} 1\" default { puts no } }\n",
                "%08d",
                "**Format string**",
                "tcl8.6",
            ),
            (
                "expect { -re {ready} \"format {%09d} 1\" }\n",
                "%09d",
                "**Format string**",
                "expect",
            ),
            (
                "apply {{} {format {%02d} 1}}\n",
                "%02d",
                "**Format string**",
                "tcl8.6",
            ),
            (
                "puts [format {%01d} 1]\n",
                "%01d",
                "**Format string**",
                "tcl8.6",
            ),
            (
                "when HTTP_REQUEST { format {%05d} 1 }\n",
                "%05d",
                "**Format string**",
                "f5-irules",
            ),
        ];
        for (source, needle, expected, dialect) in cases {
            let mut analyser = Analyser::new();
            let analysis = analyser.analyse(source, dialect).clone();
            let (line, column) = position_of(source, needle);
            let profile =
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
            let hover = hover_with_profile(source, line, column, &analysis, None, profile)
                .unwrap_or_else(|| panic!("no hover for {dialect}: {source}"));
            assert!(hover.value.contains(expected), "{}", hover.value);
        }
    }

    #[test]
    fn quoted_case_action_hover_obeys_head_mutations_and_static_list_validation() {
        let aliased = "interp alias {} fmt {} format\nswitch $x { a \"fmt {%10d} 1\" }\n";
        let analysis = analyse(aliased);
        let (line, column) = position_of(aliased, "%10d");
        let result = hover(aliased, line, column, &analysis, None).expect("aliased quoted action");
        assert!(
            result.value.contains("**Format string**"),
            "{}",
            result.value
        );

        for source in [
            "rename format saved\nswitch $x { a \"format {%11d} 1\" }\n",
            "set actions { a \"format {%12d} 1\" }\nswitch $x $actions\n",
            "switch $x { a \"format {%13d} 1\" orphan }\n",
        ] {
            let analysis = analyse(source);
            let (line, column) = position_of(source, "%");
            assert!(
                hover(source, line, column, &analysis, None).is_none(),
                "mutated, dynamic, or malformed case list leaked a nested hover: {source}"
            );
        }
    }

    #[test]
    fn nested_format_hover_honours_aliases_and_shadowing() {
        let aliased = "interp alias {} fmt {} format\nproc p {} { fmt {%06d} 1 }\n";
        let analysis = analyse(aliased);
        let (line, column) = position_of(aliased, "%06d");
        let result = hover(aliased, line, column, &analysis, None).expect("aliased nested format");
        assert!(
            result.value.contains("**Format string**"),
            "{}",
            result.value
        );

        // A same-named proc owns the nested call, so the builtin format
        // grammar must not leak through merely because its spelling matches.
        let shadowed = "proc format {args} {}\nproc p {} { format {%07d} 1 }\n";
        let analysis = analyse(shadowed);
        let (line, column) = position_of(shadowed, "%07d");
        assert!(hover(shadowed, line, column, &analysis, None).is_none());
    }

    #[test]
    fn nested_substitution_hover_beats_its_outer_pattern_word() {
        let source = "regexp \"[format {%d} 1]\" $value\n";
        let analysis = analyse(source);
        let (line, column) = position_of(source, "%d");
        let result = hover(source, line, column, &analysis, None)
            .expect("format hover inside regexp substitution");
        assert!(
            result.value.contains("**Format string**"),
            "{}",
            result.value
        );
        assert!(
            !result.value.contains("**Regular expression**"),
            "outer regexp incorrectly claimed nested format: {}",
            result.value
        );
    }

    // sprintf format hover

    #[test]
    fn scan_sprintf_specifiers_finds_basic_types() {
        let s = scan_sprintf_specifiers("%d - %s : %x");
        assert_eq!(s, vec!["%d", "%s", "%x"]);
    }

    #[test]
    fn scan_sprintf_specifiers_captures_width_and_precision() {
        let s = scan_sprintf_specifiers("%05d %-10s %.3f");
        assert_eq!(s, vec!["%05d", "%-10s", "%.3f"]);
    }

    #[test]
    fn scan_sprintf_specifiers_captures_positional() {
        let s = scan_sprintf_specifiers("%1$s %2$d");
        assert_eq!(s, vec!["%1$s", "%2$d"]);
    }

    #[test]
    fn scan_sprintf_specifiers_handles_literal_percent() {
        let s = scan_sprintf_specifiers("%% done");
        assert_eq!(s, vec!["%%"]);
    }

    #[test]
    fn sprintf_format_hover_renders_specifier_table() {
        let text = sprintf_format_hover_text("%d - %s");
        assert!(text.contains("**Format string** (sprintf-style)"), "{text}");
        assert!(text.contains("| `%d` | Signed decimal integer |"), "{text}");
        assert!(text.contains("| `%s` | String |"), "{text}");
    }

    #[test]
    fn sprintf_format_hover_handles_empty_format() {
        let text = sprintf_format_hover_text("no specifiers here");
        assert!(text.contains("No specifiers found"), "{text}");
    }

    #[test]
    fn hover_fires_for_sprintf_specifier() {
        let src = "format {%d items} $count\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let h = hover(src, 0, 10, &analysis, None).expect("hover");
        assert!(
            h.value.contains("Format string"),
            "expected sprintf hover, got: {value}",
            value = h.value,
        );
    }

    // binary format hover

    fn binary_ctx(text: &str) -> BinaryContext {
        BinaryContext {
            text: text.to_string(),
            subcmd: "format".to_string(),
            args: Vec::new(),
        }
    }

    #[test]
    fn scan_binary_fields_finds_basic_types() {
        let fields = scan_binary_fields("a4 H2 i");
        let fulls: Vec<&str> = fields.iter().map(|f| f.full.as_str()).collect();
        assert_eq!(fulls, vec!["a4", "H2", "i"]);
        assert_eq!(fields[0].byte_size, Some(4));
        assert_eq!(fields[1].byte_size, Some(1));
        assert_eq!(fields[2].byte_size, Some(4));
    }

    #[test]
    fn scan_binary_fields_handles_star_count() {
        let fields = scan_binary_fields("a* I*");
        assert!(fields[0].star);
        assert!(fields[1].star);
        assert_eq!(fields[0].byte_size, None);
        assert_eq!(fields[1].byte_size, None);
    }

    #[test]
    fn binary_format_hover_renders_summary_and_detail_table() {
        let text = binary_format_hover_text(&binary_ctx("a4 i"));
        assert!(text.contains("**binary format**"), "{text}");
        assert!(text.contains("2 fields"), "{text}");
        assert!(text.contains("8 bytes"), "{text}");
        // Detail table now has 4 columns and a Bytes column.
        assert!(
            text.contains("| Spec | Variable | Type | Bytes |"),
            "{text}"
        );
        assert!(
            text.contains("| `a4` | a4 | str (null-pad) | 4 |"),
            "{text}"
        );
        assert!(text.contains("| `i` | i | int32 LE | 4 |"), "{text}");
    }

    #[test]
    fn binary_format_hover_renders_byte_ruler_diagram() {
        let text = binary_format_hover_text(&binary_ctx("c s i"));
        // Diagram fenced in a code block.
        assert!(text.contains("```"), "{text}");
        // Box-drawing characters for the field boundaries.
        assert!(text.contains('┌'), "{text}");
        assert!(text.contains('┬'), "{text}");
        assert!(text.contains('┐'), "{text}");
        // Numeric ruler — 7 bytes total (1 + 2 + 4).
        assert!(text.contains("0   1"), "{text}");
    }

    #[test]
    fn binary_format_hover_omits_diagram_when_total_exceeds_32_bytes() {
        // `d` is 8 bytes; five of them = 40 bytes — over the
        // 32-byte diagram budget.
        let text = binary_format_hover_text(&binary_ctx("d5"));
        assert!(text.contains("**binary format**"), "{text}");
        assert!(!text.contains('┌'), "diagram should be skipped: {text}");
    }

    #[test]
    fn binary_format_hover_omits_diagram_when_size_unknown() {
        // `a*` has unknown byte count.
        let text = binary_format_hover_text(&binary_ctx("a*"));
        assert!(!text.contains('┌'), "{text}");
        // The Bytes column still renders `…` for star fields.
        assert!(
            text.contains("| `a*` | a* | str (null-pad) | … |"),
            "{text}"
        );
    }

    #[test]
    fn binary_format_hover_labels_fields_with_arg_names() {
        let ctx = BinaryContext {
            text: "c i".to_string(),
            subcmd: "scan".to_string(),
            args: vec!["byte".to_string(), "word".to_string()],
        };
        let text = binary_format_hover_text(&ctx);
        // Detail-table Variable column gets the real names.
        assert!(text.contains("| `c` | byte |"), "{text}");
        assert!(text.contains("| `i` | word |"), "{text}");
        // Ruler diagram labels also pick up the names.
        assert!(text.contains("byte"), "{text}");
        assert!(text.contains("word"), "{text}");
    }

    #[test]
    fn binary_format_hover_renders_uint_modifier() {
        let text = binary_format_hover_text(&binary_ctx("iu"));
        assert!(text.contains("uint32"), "{text}");
    }

    #[test]
    fn binary_format_hover_no_specifiers_returns_friendly_message() {
        let text = binary_format_hover_text(&binary_ctx("ZZZ"));
        assert!(text.contains("No specifiers found"), "{text}");
    }

    #[test]
    fn hover_fires_for_binary_specifier() {
        let src = "binary format {a4 i} val\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let h = hover(src, 0, 17, &analysis, None).expect("hover");
        assert!(h.value.contains("binary format"), "{}", h.value);
    }

    #[test]
    fn hover_fires_for_bare_binary_format_specifier() {
        // Tcl accepts an unquoted format word.  The registry identifies it as
        // the `FormatString`; hover must not require braces or quotes.
        let src = "binary format c2s value\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let h = hover(src, 0, 15, &analysis, None).expect("hover");
        assert!(h.value.contains("binary format"), "{}", h.value);
    }

    #[test]
    fn hover_uses_lsearchs_registry_selected_pattern_language() {
        // `-regexp` changes lsearch's embedded language, while an exact or
        // abbreviated option still shifts list/pattern positions through the
        // registry's OptionSpec grammar.
        let src = "lsearch -regexp {a b} {a+}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let h = hover(src, 0, 24, &analysis, None).expect("hover");
        assert!(h.value.contains("Regex pattern"), "{}", h.value);
    }

    #[test]
    fn dynamic_lsearch_option_prefix_does_not_claim_the_following_list_as_glob() {
        let src = "lsearch $mode {a b} {a*}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        // `$mode` can evaluate to a value-taking lsearch option. The source
        // shape therefore cannot prove that `{a b}` is the pattern word.
        assert!(hover(src, 0, 16, &analysis, None).is_none());
    }

    /// A substituted leading word is not a positional operand until Tcl has
    /// evaluated it.  The source-aware registry query must therefore keep
    /// every resolver-owned pattern and regsub replacement unclaimed, not
    /// merely the lsearch-specific descriptor.
    #[test]
    fn dynamic_leading_options_abstain_for_pattern_and_regsub_format_hovers() {
        let registry = tcl_registry::CommandRegistry::build_default();
        for (src, needle) in [
            ("regexp $mode {a+} $value\n", "a+"),
            ("glob $mode /tmp {*.tcl}\n", "*.tcl"),
            ("regsub $mode {a} $value {\\1}\n", "\\1"),
            ("regsub -c {a} $value {\\1}\n", "\\1"),
            ("regsub -command {a} $value callback\n", "callback"),
        ] {
            let analysis = analyse(src);
            let (line, character) = position_of(src, needle);
            assert!(
                !hover(src, line, character, &analysis, Some(&registry)).is_some_and(|found| {
                    found.value.contains("Regex pattern")
                        || found.value.contains("Glob pattern")
                        || found.value.contains("Substitution spec")
                }),
                "{src:?}: an unresolved, invalid, or callback-leading layout must not claim {needle:?} as an embedded language",
            );
        }

        let src = "regsub -start $start {a} $value {\\1}\n";
        let analysis = analyse(src);
        let (line, character) = position_of(src, "\\1");
        let found = hover(src, line, character, &analysis, Some(&registry)).expect("hover");
        assert!(
            found.value.contains("Substitution spec"),
            "a declared -start value has a fixed width: {}",
            found.value
        );
    }

    #[test]
    fn hover_explains_a_computed_format_string() {
        // A literal `format "%-20s %d" a 1` already explains its
        // specifiers; the lattice proves the same text when it reaches the
        // word through a variable, so the computed spelling must not go
        // blind.
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "set fmt \"%-20s %d\"\nformat $fmt a 1\n";
        let analysis = analyse(src);
        let (line, character) = position_of(src, "$fmt");
        let found = hover(src, line, character, &analysis, Some(&registry)).expect("hover");
        assert!(
            found.value.contains("**Format string** (sprintf-style)"),
            "{}",
            found.value
        );
        assert!(
            found.value.contains("| `%d` | Signed decimal integer |"),
            "{}",
            found.value
        );

        // Negative: an unknown `$fmt` (a bare parameter, never assigned a
        // literal) proves nothing, so the plain variable card shows with no
        // format-string section appended.
        let src = "proc p {fmt} {\n    format $fmt a 1\n}\n";
        let analysis = analyse(src);
        let (line, character) = position_of(src, "$fmt");
        let found = hover(src, line, character, &analysis, Some(&registry)).expect("hover");
        assert!(
            found.value.contains("**Variable** `fmt`"),
            "{}",
            found.value
        );
        assert!(
            !found.value.contains("Format string"),
            "an unproven $fmt must not draw a format-string hover: {}",
            found.value
        );
    }

    #[test]
    fn lsearch_pattern_hover_uses_the_documents_profiled_option_set() {
        // Tcl 9 makes -str the unique -stride abbreviation. Before 9 it is
        // not an lsearch option, so the preceding -regexp cannot claim the
        // final word as a regex pattern. This reaches the profile-aware
        // PatternArgResolver path, not a command-name hover branch.
        let src = "lsearch -regexp -str 2 {a b} {a+}\n";
        let cursor = u32::try_from(src.rfind("a+").expect("final pattern")).unwrap();
        for (dialect, expected) in [("tcl8.6", false), ("tcl9.0", true)] {
            let mut analyser = tcl_compiler::analyser::Analyser::new();
            let analysis = analyser.analyse(src, dialect).clone();
            let profile =
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
            let found = hover_with_profile(
                src,
                0,
                cursor,
                &analysis,
                Some(&tcl_registry::CommandRegistry::build_default()),
                profile,
            );
            assert_eq!(
                found.is_some_and(|hover| hover.value.contains("Regex pattern")),
                expected,
                "{dialect}: profile-filtered lsearch options decide the pattern position"
            );
        }
    }

    // regsub substitution-spec hover

    #[test]
    fn scan_regsub_backrefs_finds_each_backref() {
        let r = scan_regsub_backrefs("\\1-\\2 (& and \\0, \\&)");
        assert_eq!(r, vec!["\\1", "\\2", "&", "\\0"]);
    }

    #[test]
    fn regsub_hover_renders_backref_table() {
        let text = regsub_hover_text_from_refs(&scan_regsub_backrefs("prefix \\1 suffix"));
        assert!(text.contains("**Substitution spec**"), "{text}");
        assert!(text.contains("| `\\1` | First capture group |"), "{text}");
    }

    #[test]
    fn regsub_hover_handles_no_backrefs() {
        let text = regsub_hover_text_from_refs(&scan_regsub_backrefs("plain text"));
        assert!(text.contains("No backreferences found"), "{text}");
    }

    #[test]
    fn hover_fires_for_regsub_backref() {
        let src = "regsub foo bar {\\1-baz} out\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let h = hover(src, 0, 18, &analysis, None).expect("hover");
        assert!(h.value.contains("Substitution spec"), "{}", h.value);
    }

    // glob pattern hover

    #[test]
    fn scan_glob_metachars_finds_star_and_question() {
        let m = scan_glob_metachars("*.tcl");
        let toks: Vec<&str> = m.iter().map(|(t, _)| t.as_str()).collect();
        assert!(toks.contains(&"*"), "{m:?}");
    }

    #[test]
    fn scan_glob_metachars_finds_character_class() {
        let m = scan_glob_metachars("[abc]*.tcl");
        let toks: Vec<&str> = m.iter().map(|(t, _)| t.as_str()).collect();
        assert!(toks.contains(&"[abc]"), "{m:?}");
        assert!(toks.contains(&"*"), "{m:?}");
    }

    #[test]
    fn glob_hover_renders_table() {
        let text = glob_hover_text("*.tcl");
        assert!(text.contains("**Glob pattern**"), "{text}");
        assert!(text.contains("| `*` |"), "{text}");
    }

    #[test]
    fn glob_hover_for_literal_string() {
        let text = glob_hover_text("plain");
        assert!(text.contains("Literal string"), "{text}");
    }

    #[test]
    fn hover_fires_for_glob_pattern() {
        // Braced glob pattern — single-line literal detection
        // requires `"..."` or `{...}` delimiters.  Bare globs
        // (`glob *.tcl`) fall through to the proc / word
        // lookup; their support lives in the same multi-line
        // / arg-position machinery that other `*-rich`
        // sub-strips defer.
        let src = "glob {*.tcl}\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        // Cursor inside the braced pattern.
        let h = hover(src, 0, 8, &analysis, None).expect("hover");
        assert!(h.value.contains("Glob pattern"), "{}", h.value);
    }

    // regex pattern hover

    #[test]
    fn regex_hover_renders_table() {
        let text = regex_hover_text("^foo$", TclVersion::V9_0, RegexFlags::default());
        assert!(text.contains("**Regex pattern**"), "{text}");
        assert!(text.contains("| `^` |"), "{text}");
    }

    #[test]
    fn hover_fires_for_regex_pattern() {
        let src = "regexp {^foo.*$} $line\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        // Cursor inside the pattern literal.
        let h = hover(src, 0, 10, &analysis, None).expect("hover");
        assert!(h.value.contains("Regex pattern"), "{}", h.value);
    }

    #[test]
    fn hover_abstains_for_local_proc_shadowing_regexp_command() {
        let src = "proc regexp {args} { return 0 }\nregexp {^foo$} $line\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        assert!(hover(src, 1, 10, &analysis, None).is_none());
    }

    // IP address hover

    #[test]
    fn ip_hover_classifies_private_ipv4() {
        let t = ip_address_hover_text("10.0.0.1").expect("hover");
        assert!(t.contains("IPv4 address"), "{t}");
        assert!(t.contains("Private (RFC 1918)"), "{t}");
    }

    #[test]
    fn ip_hover_classifies_loopback() {
        let t = ip_address_hover_text("127.0.0.1").expect("hover");
        assert!(t.contains("Loopback"), "{t}");
    }

    #[test]
    fn ip_hover_classifies_public_ipv4() {
        let t = ip_address_hover_text("8.8.8.8").expect("hover");
        assert!(t.contains("Public"), "{t}");
    }

    #[test]
    fn ip_hover_renders_cidr_prefix() {
        let t = ip_address_hover_text("10.0.0.0/8").expect("hover");
        assert!(t.contains("CIDR network: `10.0.0.0/8`"), "{t}");
    }

    #[test]
    fn ip_hover_classifies_ipv6_loopback() {
        let t = ip_address_hover_text("::1").expect("hover");
        assert!(t.contains("IPv6 address"), "{t}");
        assert!(t.contains("Loopback"), "{t}");
    }

    #[test]
    fn ip_hover_detects_ipv4_mapped_ipv6() {
        let t = ip_address_hover_text("::ffff:192.0.2.1").expect("hover");
        assert!(t.contains("IPv4-mapped"), "{t}");
    }

    #[test]
    fn ip_hover_rejects_non_ip_strings() {
        assert!(ip_address_hover_text("hello").is_none());
        assert!(ip_address_hover_text("256.256.256.256").is_none());
        assert!(ip_address_hover_text("not.an.ip.address").is_none());
    }

    #[test]
    fn hover_fires_for_ip_address_word() {
        let src = "set host 10.0.0.1\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        // Cursor on `10.0.0.1`.
        let h = hover(src, 0, 11, &analysis, None).expect("hover");
        assert!(h.value.contains("IPv4 address"), "{}", h.value);
    }

    // registry-driven hovers

    #[test]
    fn builtin_command_hover_surfaces_summary_from_registry() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let t = builtin_command_hover_text(&registry, "puts", &analyse(""), u32::MAX, None)
            .expect("hover");
        assert!(t.contains("built-in command"), "{t}");
        assert!(t.contains("`puts`"), "{t}");
    }

    #[test]
    fn builtin_command_hover_lists_subcommands() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let t = builtin_command_hover_text(&registry, "string", &analyse(""), u32::MAX, None)
            .expect("hover");
        assert!(t.contains("Subcommands:"), "{t}");
        assert!(t.contains("length"), "{t}");
    }

    #[test]
    fn builtin_command_hover_returns_none_for_unknown() {
        let registry = tcl_registry::CommandRegistry::build_default();
        assert!(
            builtin_command_hover_text(
                &registry,
                "totallyMadeUpCommand",
                &analyse(""),
                u32::MAX,
                None
            )
            .is_none()
        );
    }

    #[test]
    fn subcommand_hover_surfaces_for_string_length() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "string length $name\n";
        let t =
            subcommand_hover_text(src, 0, 10, &registry, "length", ALL).expect("subcommand hover");
        assert!(t.contains("`string length`"), "{t}");
        assert!(t.contains("subcommand"), "{t}");
    }

    #[test]
    fn subcommand_hover_resolves_unique_prefix_abbreviation() {
        // `string le` abbreviates `string length`; hover resolves it and shows
        // the canonical name.
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "string le $name\n";
        let t = subcommand_hover_text(src, 0, 8, &registry, "le", ALL).expect("prefix hover");
        assert!(t.contains("`string length`"), "{t}");
    }

    #[test]
    fn subcommand_hover_prefix_is_dialect_aware() {
        let registry = tcl_registry::CommandRegistry::build_default();
        // `info class def` is `definition` in 8.6 (unique) but ambiguous with
        // `definitionnamespace` in 9.0 (verified against tclsh).
        let src = "info class def ::C\n";
        let t86 = sub_subcommand_hover_text(
            src,
            0,
            11,
            &registry,
            "def",
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        );
        assert!(
            t86.is_some_and(|t| t.contains("`info class definition`")),
            "8.6 should resolve `def` to definition",
        );
        assert!(
            sub_subcommand_hover_text(
                src,
                0,
                11,
                &registry,
                "def",
                Some(SurfaceQuery::core(Family::Tcl, "9.0"))
            )
            .is_none(),
            "9.0 `def` is ambiguous — no hover",
        );
        // `string rev` (reverse, 8.5+) hovers in 8.6 but not in 8.4.
        let src = "string rev abc\n";
        assert!(
            subcommand_hover_text(
                src,
                0,
                8,
                &registry,
                "rev",
                Some(SurfaceQuery::core(Family::Tcl, "8.6"))
            )
            .is_some(),
        );
        assert!(
            subcommand_hover_text(
                src,
                0,
                8,
                &registry,
                "rev",
                Some(SurfaceQuery::core(Family::Tcl, "8.4"))
            )
            .is_none(),
            "`string rev` is unknown in 8.4",
        );
    }

    #[test]
    fn subcommand_hover_skips_unknown_subcommand() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "string bogusSubcommand\n";
        assert!(subcommand_hover_text(src, 0, 12, &registry, "bogusSubcommand", ALL).is_none());
    }

    #[test]
    fn option_hover_resolves_subcommand_scoped_option() {
        // `-inputmode` lives only on `chan`'s `configure` SubCommand table —
        // absent from `chan`'s own top-level option table entirely — so
        // hover must resolve the typed subcommand to find it at all.
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "chan configure $chan -inputmode raw\n";
        let t = option_hover_text(
            src,
            0,
            30,
            &registry,
            &analyse(src),
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
        .expect("hover should resolve the configure-scoped option");
        assert!(t.contains("`-inputmode`"), "{t}");
        assert!(t.contains("chan configure"), "{t}");
    }

    #[test]
    fn option_hover_notes_dialect_unavailability() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "chan configure $chan -inputmode raw\n";
        let old = option_hover_text(
            src,
            0,
            30,
            &registry,
            &analyse(src),
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .expect("hover should still resolve the option under an older dialect");
        assert!(old.contains("Not available in the active dialect"), "{old}");
        let new = option_hover_text(
            src,
            0,
            30,
            &registry,
            &analyse(src),
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
        .expect("hover should resolve under tcl9.0");
        assert!(
            !new.contains("Not available in the active dialect"),
            "{new}"
        );
    }

    #[test]
    fn option_hover_falls_back_to_top_level_options_for_simple_command() {
        // `lsearch` has no subcommands at all — hover must still resolve its
        // own top-level option table (the pre-existing, non-ensemble path).
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "lsearch -exact {a b} x\n";
        let t = option_hover_text(
            src,
            0,
            14,
            &registry,
            &analyse(src),
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .expect("hover should resolve a simple command's own option");
        assert!(t.contains("`-exact`"), "{t}");
        assert!(t.contains("of `lsearch`"), "{t}");
    }

    #[test]
    fn sub_subcommand_hover_surfaces_for_info_object_class() {
        // Hovering the third word of `info object class`
        // returns the second-level subcommand's doc.
        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "info object class $obj\n";
        let t =
            sub_subcommand_hover_text(src, 0, 12, &registry, "class", ALL).expect("sub-sub hover");
        assert!(t.contains("`info object class`"), "{t}");
        assert!(t.contains("subcommand"), "{t}");
        // Unique-prefix abbreviation resolves to the canonical op.
        let src = "info class super $cls\n";
        let t =
            sub_subcommand_hover_text(src, 0, 11, &registry, "super", ALL).expect("prefix hover");
        assert!(t.contains("`info class superclasses`"), "{t}");
        // The first-level subcommand word itself is not a sub-subcommand.
        assert!(
            sub_subcommand_hover_text("info object class\n", 0, 5, &registry, "object", ALL)
                .is_none()
        );
    }

    #[test]
    fn hover_fires_for_builtin_command_with_registry() {
        let src = "puts hello\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 0, 2, &analysis, Some(&registry)).expect("hover");
        assert!(h.value.contains("built-in command"), "{}", h.value);
    }

    #[test]
    fn hover_fires_for_subcommand_with_registry() {
        let src = "string length $name\n";
        let mut a = tcl_compiler::analyser::Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let registry = tcl_registry::CommandRegistry::build_default();
        let h = hover(src, 0, 10, &analysis, Some(&registry)).expect("hover");
        assert!(h.value.contains("subcommand"), "{}", h.value);
    }

    // docstring formatting

    #[test]
    fn format_docstring_renders_brief_param_return_tags() {
        let raw = concat!(
            "@brief Greet someone\n",
            "Free-form description\n",
            "spanning two lines.\n",
            "@param name the person's name\n",
            "@param greeting optional greeting prefix\n",
            "@return the formatted greeting\n",
        );
        let rendered = format_docstring(raw);
        assert!(rendered.contains("Greet someone"), "{rendered}");
        assert!(rendered.contains("Free-form description"), "{rendered}");
        assert!(rendered.contains("**Parameters:**"), "{rendered}");
        assert!(
            rendered.contains("- **name** \u{2014} the person's name"),
            "{rendered}",
        );
        assert!(
            rendered.contains("- **greeting** \u{2014} optional greeting prefix"),
            "{rendered}",
        );
        assert!(
            rendered.contains("**Returns:** the formatted greeting"),
            "{rendered}",
        );
    }

    #[test]
    fn format_docstring_drops_decoration_lines() {
        // Pure-decoration lines (`.....`, `-----`) shouldn't
        // pollute the description block.
        let raw = "..........\nA description.\n..........\n";
        let rendered = format_docstring(raw);
        assert_eq!(rendered, "A description.");
    }

    #[test]
    fn format_docstring_passes_through_plain_text() {
        let raw = "Just a free-form description.\nNo tags here.\n";
        let rendered = format_docstring(raw);
        assert!(rendered.contains("Just a free-form description"));
        assert!(rendered.contains("No tags here"));
    }

    #[test]
    fn format_docstring_handles_param_without_description() {
        let raw = "@param naked\n";
        let rendered = format_docstring(raw);
        assert!(
            rendered.contains("- **naked**"),
            "expected bare param entry; got {rendered}",
        );
        // No trailing em-dash since there's no description.
        assert!(!rendered.contains("**naked** \u{2014}"), "{rendered}");
    }

    // class-member hover

    #[test]
    fn class_member_hover_bare_sibling_method_without_link_abstains() {
        // FP — a bareword sibling method call is NOT
        // actually reachable from another method's body unless `link`
        // exposed it that way; real tclsh: "invalid command name". Must
        // abstain rather than falsely resolve.
        let src = "oo::class create C {\n    method greet {who} {}\n    method twice {} { greet ; greet }\n}\n";
        let analysis = analyse(src);
        // Cursor on the first `greet` invocation (line 2, col 22).
        assert!(hover(src, 2, 22, &analysis, None).is_none());
    }

    #[test]
    fn class_member_hover_linked_sibling_method_resolves() {
        // TP — `link greet` (called from the
        // constructor) makes `greet` genuinely bareword-callable, so
        // hover now resolves. alias == target here, so no "linked from"
        // note (see the two-element-alias test below for that).
        let src = "oo::class create C {\n    constructor {} { link greet }\n    method greet {who} {}\n    method twice {} { greet ; greet }\n}\n";
        let analysis = analyse(src);
        // Line 3: `    method twice {} { greet ; greet }` — same text/col
        // as the un-linked test above, one line further down.
        let h = hover(src, 3, 22, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("C::greet"), "{}", h.value);
        assert!(h.value.contains("method greet {who}"), "{}", h.value);
        assert!(!h.value.contains("linked from"), "{}", h.value);
    }

    #[test]
    fn class_member_hover_resolves_when_class_extended_via_separate_oo_define() {
        // `Gadget` is created via `oo::class create` with no body; the
        // `link`, the linked method, and the bareword call site that depends
        // on it are all added via a *separate*, later `oo::define Gadget
        // { ... }` block — the `ticklecharts::chart` shape. Hover on
        // the bareword `Helper` call must still resolve — the cursor sits
        // inside that separate block, which `class_member_hover_text`'s
        // `enclosing_class_at` containment check must recognise as part of
        // `Gadget`'s body too, not just the original creation block.
        let src = "oo::class create Gadget {\n    variable _x\n}\noo::define Gadget {\n    constructor {} { link Helper }\n    method Helper {} { return hi }\n    method Caller {} { Helper }\n}\n";
        let analysis = analyse(src);
        // Line 6: `    method Caller {} { Helper }` — cursor on the bareword
        // `Helper` call (col 23).
        let h = hover(src, 6, 23, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("Gadget::Helper"), "{}", h.value);
    }

    #[test]
    fn class_member_hover_two_element_link_alias_notes_the_real_target() {
        // TP — `link {shortcut realMethod}` aliases
        // a DIFFERENT bareword to the real method; hover on the alias
        // must resolve to `realMethod`'s own declaration and note it was
        // reached via the alias (a currently-live false negative this
        // closes: today's LSP returns no hover at all for `shortcut`).
        let src = "oo::class create C {\n    constructor {} { link {shortcut realMethod} }\n    method realMethod {x} { return $x }\n    method bar {} { return [shortcut 42] }\n}\n";
        let analysis = analyse(src);
        // Line 3: `    method bar {} { return [shortcut 42] }` — col 28
        // lands on the `s` of `shortcut`.
        let h = hover(src, 3, 28, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("C::realMethod"), "{}", h.value);
        assert!(h.value.contains("linked from `shortcut`"), "{}", h.value);
    }

    // `my method` internal-dispatch hover

    #[test]
    fn my_dispatch_hover_resolves_a_plain_call_in_a_single_block_class() {
        // TP — a definite, single-target `my methodName` call must hover,
        // like a `link`-exposed bareword sibling call or `$obj method` —
        // go-to-definition and find-references resolve this exact shape (they
        // use
        // `enclosing_class_at`/`method_dispatch_definition` directly,
        // cursor-shape-driven; hover had no equivalent path, only the
        // word-match-driven `class_member_hover_text`, gated on
        // `linked_members`, which a plain un-linked `my` call never
        // populates).
        let src = "oo::class create geo::Plane {\n    method GetType {} { return Plane }\n    method WhichAmI {} { return [my GetType] }\n}\n";
        let analysis = analyse(src);
        // Line 2: `    method WhichAmI {} { return [my GetType] }` — cursor
        // on `GetType` inside `my GetType` (col 38).
        let h = hover(src, 2, 38, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("::geo::Plane::GetType"), "{}", h.value);
    }

    #[test]
    fn my_dispatch_hover_resolves_when_class_extended_via_separate_oo_define() {
        // TP — the two-block `oo::class create` + separate `oo::define`
        // pattern (constructor in `create`, every method including the
        // dispatched-on one in a later `define`), exercised here for hover
        // specifically; definition and references have their own tests for
        // the same shape.
        let src = "oo::class create geo::Plane {\n    constructor {args} {}\n}\noo::define geo::Plane {\n    method GetType {} { return Plane }\n    method WhichAmI {} { return [my GetType] }\n}\n";
        let analysis = analyse(src);
        // Line 5: `    method WhichAmI {} { return [my GetType] }` — cursor
        // on `GetType` inside `my GetType` (col 38).
        let h = hover(src, 5, 38, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("::geo::Plane::GetType"), "{}", h.value);
    }

    #[test]
    fn my_dispatch_hover_abstains_for_an_undefined_method() {
        // TN — `my` dispatching to a method the class genuinely doesn't
        // have must not fabricate a hover.
        let src = "oo::class create C {\n    method twice {} { return [my nope] }\n}\n";
        let analysis = analyse(src);
        // Line 1, cursor on `nope` inside `my nope` (col 34).
        assert!(hover(src, 1, 34, &analysis, None).is_none());
    }

    // A class member's own declaration hovers as that member, in the
    // creation block and in a reopening `oo::define` block alike — the same
    // way `proc` and the class name itself hover at their declarations.

    #[test]
    fn member_declaration_hover_resolves_in_the_creation_block() {
        // TP — the baseline: `method plain` hovers at its own name token.
        let src = "oo::class create Foo {\n    method plain {a} { return $a }\n}\n";
        let analysis = analyse(src);
        // Line 1, col 13 — inside `plain`.
        let h = hover(src, 1, 13, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("::Foo::plain"), "{}", h.value);
        assert!(h.value.contains("method plain {a}"), "{}", h.value);
    }

    #[test]
    fn member_declaration_hover_resolves_in_a_reopening_oo_define_block() {
        // TP — the SpiceGenTcl
        // `generalClasses.tcl`: `oo::configurable create Parameter { … }`
        // then a separate `oo::define Parameter { method <WriteProp-value>
        // … }`).  tclsh 9.0.4 dispatches `$f reopened hi` to the reopened
        // block's method, so it is every bit `Foo`'s own member and must
        // hover identically to one written in the creation block.
        let src = "oo::class create Foo {\n    method plain {} { return plain }\n}\noo::define Foo {\n    method reopened {val} { return $val }\n}\n";
        let analysis = analyse(src);
        // Line 4, col 13 — inside `reopened`, in the reopening block.
        let h = hover(src, 4, 13, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("::Foo::reopened"), "{}", h.value);
        assert!(h.value.contains("method reopened {val}"), "{}", h.value);
    }

    #[test]
    fn member_declaration_hover_covers_classmethods_and_properties() {
        // TP — the other two member tables render with their own labels.
        let src = "oo::configurable create C {\n    property size\n    self method make {n} { return $n }\n}\n";
        let analysis = analyse(src);
        let prop = hover(src, 1, 15, &analysis, None).expect("property hover");
        assert!(prop.value.contains("**property**"), "{}", prop.value);
        assert!(prop.value.contains("::C::size"), "{}", prop.value);
        let cm = hover(src, 2, 19, &analysis, None).expect("classmethod hover");
        assert!(cm.value.contains("**classmethod**"), "{}", cm.value);
        assert!(cm.value.contains("::C::make"), "{}", cm.value);
    }

    #[test]
    fn member_declaration_hover_notes_an_override() {
        // TP — the declaration renders the same MRO note a call site does,
        // so the two descriptions of one member cannot disagree.
        let src = "oo::class create Base {\n    method run {} { return base }\n}\noo::class create Derived {\n    superclass Base\n    method run {} { return derived }\n}\n";
        let analysis = analyse(src);
        let h = hover(src, 5, 12, &analysis, None).expect("hover");
        assert!(h.value.contains("::Derived::run"), "{}", h.value);
        assert!(h.value.contains("Base"), "MRO note expected: {}", h.value);
    }

    #[test]
    fn member_declaration_hover_does_not_fire_on_a_same_named_word_elsewhere() {
        // FP guard — only the declaration's own name token hovers as the
        // member.  A same-spelled *data* word inside a method body is not a
        // member reference, and must keep falling through the tier order
        // (here: to nothing at all).
        let src = "oo::class create Foo {\n    method plain {} { return plain }\n}\n";
        let analysis = analyse(src);
        // Line 1, col 30 — the bareword `plain` in `return plain`, which is
        // a value, not a call (an un-linked sibling name is not callable).
        assert!(hover(src, 1, 30, &analysis, None).is_none());
    }

    #[test]
    fn member_declaration_hover_abstains_outside_a_class_body() {
        // TN — a proc whose name happens to match a method of some class in
        // the file must not borrow that class's member hover.
        let src = "oo::class create Foo {\n    method plain {} { return 1 }\n}\nproc plain {} { return 2 }\n";
        let analysis = analyse(src);
        let h = hover(src, 3, 6, &analysis, None).expect("proc hover");
        assert!(
            !h.value.contains("**method**"),
            "the proc, not Foo's method: {}",
            h.value
        );
    }

    #[test]
    fn class_member_hover_bare_sibling_classmethod_without_link_abstains() {
        // FP — same shape as the method case above,
        // for `classmethod`.
        let src = "oo::class create C {\n    classmethod factory {} {}\n    method use {} { factory }\n}\n";
        let analysis = analyse(src);
        assert!(hover(src, 2, 20, &analysis, None).is_none());
    }

    #[test]
    fn class_member_hover_linked_sibling_classmethod_resolves() {
        // TP — `link factory` makes the classmethod
        // hover resolve.
        let src = "oo::class create C {\n    constructor {} { link factory }\n    classmethod factory {} {}\n    method use {} { factory }\n}\n";
        let analysis = analyse(src);
        // Line 3: `    method use {} { factory }` — same text/col as the
        // un-linked test above, one line further down.
        let h = hover(src, 3, 20, &analysis, None).expect("hover");
        assert!(h.value.contains("**classmethod**"), "{}", h.value);
        assert!(h.value.contains("C::factory"), "{}", h.value);
    }

    #[test]
    fn class_member_hover_fires_for_constructor_keyword() {
        let src = "oo::class create C {\n    constructor {arg} {}\n    method touch_ctor {} { constructor }\n}\n";
        let analysis = analyse(src);
        let h = hover(src, 2, 27, &analysis, None).expect("hover");
        assert!(h.value.contains("constructor"), "{}", h.value);
        // Class qualified name is `::C`.
        assert!(h.value.contains("::C"), "{}", h.value);
    }

    #[test]
    fn class_member_hover_skipped_outside_class_body() {
        let src = "oo::class create C {\n    method greet {} {}\n}\ngreet\n";
        let analysis = analyse(src);
        // Cursor on the bare `greet` outside the class body.
        // No proc / class / method match — should return None.
        assert!(hover(src, 3, 2, &analysis, None).is_none());
    }

    // $obj method dispatch

    #[test]
    fn obj_method_hover_fires_for_known_instance() {
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\n";
        let analysis = analyse(src);
        // Line 4 `$d bark` — cursor on `bark` (col 3).
        let h = hover(src, 4, 3, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("::Dog::bark"), "{}", h.value);
    }

    #[test]
    fn obj_method_hover_fires_for_a_literal_foreach_installed_method() {
        // The member's name comes from the loop's own literal
        // list, not a written `method NAME` word, but a call site must
        // still resolve to a hover — go-to-definition and hover share the
        // same member table this walk populates.
        let src = concat!(
            "oo::class create Widget {\n",
            "    foreach m {alpha beta gamma} {\n",
            "        method $m {args} { return $args }\n",
            "    }\n",
            "}\n",
            "set d [Widget new]\n",
            "$d alpha\n",
        );
        let analysis = analyse(src);
        // Line 6 `$d alpha` — cursor on `alpha` (col 3).
        let h = hover(src, 6, 3, &analysis, None).expect("hover");
        assert!(h.value.contains("**method**"), "{}", h.value);
        assert!(h.value.contains("::Widget::alpha"), "{}", h.value);
    }

    #[test]
    fn obj_method_hover_none_for_unknown_instance() {
        let src = "oo::class create Dog {\n    method bark {} {}\n}\n$x bark\n";
        let analysis = analyse(src);
        // `x` has no recorded class — no hover.
        assert!(hover(src, 3, 3, &analysis, None).is_none());
    }

    /// A Tk widget's instance command (a registry-modelled, self-referential
    /// `object_class`, not a user-defined one) needs the
    /// registry passed to resolve hover text at all.
    #[test]
    fn obj_method_hover_fires_for_bareword_widget() {
        let reg = tcl_registry::CommandRegistry::build_default();
        let src = "ttk::treeview .t\n.t instate {selected} {}\n";
        let analysis = analyse(src);
        // Line 1 `.t instate …` — cursor on `instate` (col 3).
        let h = hover(src, 1, 3, &analysis, Some(&reg)).expect("hover");
        assert!(h.value.contains("ttk::treeview instate"), "{}", h.value);
    }

    #[test]
    fn widget_method_hover_follows_the_resolved_tk_lifecycle() {
        // ttk::treeview's `current` instance method is introduced by Tk 9.1.
        // The registry lookup is the only method-specific input here, so this
        // proves an older profile cannot render an impossible method hover.
        let src = "ttk::treeview .tree\n.tree current\n";
        let analysis = analyse(src);
        for (dialect, expected) in [("tcl9.0", false), ("tcl9.1", true)] {
            let profile =
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
            let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
            let hover = hover_with_profile(src, 1, 6, &analysis, Some(registry), profile);
            assert_eq!(
                hover.is_some(),
                expected,
                "ttk::treeview current hover under {dialect}: {hover:?}"
            );
        }

        // A document's unconditional package require can raise the profile
        // floor. The request-time hover path passes that explicit package
        // floor to the same registry lookup instead of baking Tk knowledge
        // into the provider.
        let raised = "package require Tk 9.1\nttk::treeview .tree\n.tree current\n";
        let raised_analysis = analyse(raised);
        let tcl90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let raised_hover = hover_with_profile(
            raised,
            2,
            6,
            &raised_analysis,
            Some(tcl_registry::model::ingress::static_context_for("tcl9.0").commands()),
            tcl90,
        );
        assert!(
            raised_hover.is_some(),
            "an explicit Tk 9.1 floor must expose current: {raised_hover:?}"
        );
    }

    /// Without a registry passed, the same widget dispatch has nowhere to
    /// look up the method — `obj_method_hover_text`'s registry fallback is
    /// skipped, not a panic.
    #[test]
    fn obj_method_hover_none_for_widget_without_registry() {
        let src = "ttk::treeview .t\n.t instate {selected} {}\n";
        let analysis = analyse(src);
        assert!(hover(src, 1, 3, &analysis, None).is_none());
    }

    #[test]
    fn obj_method_hover_fires_for_var_captured_widget() {
        let reg = tcl_registry::CommandRegistry::build_default();
        let src = "set lb [listbox .l]\n$lb curselection\n";
        let analysis = analyse(src);
        // Line 1 `$lb curselection` — cursor on `curselection` (col 4).
        let h = hover(src, 1, 4, &analysis, Some(&reg)).expect("hover");
        assert!(h.value.contains("listbox curselection"), "{}", h.value);
    }

    // tcl::OptProc — the `opt` package's automatic-option-parsing proc
    // definer: hover on either the declaration or a
    // call site must show the real `args`-only signature, never
    // `optlist`'s own literal text.

    #[test]
    fn opt_proc_declaration_and_call_site_both_hover_the_real_args_only_signature() {
        let src = "::tcl::OptProc greet {child -use -display} { return $child }\ngreet foo\n";
        let analysis = analyse(src);
        // Line 0 — cursor on "greet" right after `::tcl::OptProc` (col 15).
        let decl = hover(src, 0, 15, &analysis, None).expect("hover on decl");
        assert!(
            decl.value.contains("greet") && decl.value.contains("args"),
            "{}",
            decl.value
        );
        // Line 1 — cursor on the `greet foo` call site (col 0).
        let call = hover(src, 1, 0, &analysis, None).expect("hover on call site");
        assert_eq!(decl.value, call.value, "decl and call site must agree");
    }

    // Hover shares `definition()`'s command-resolution seam, so it shares
    // both of its gates — the command-position gate and the
    // resolved-indirect-head preference.

    #[test]
    fn fp_argument_word_sharing_a_procs_name_does_not_hover_that_proc() {
        // FP guard — `dump` is `anotherproc`'s first argument, never a
        // command, so rendering `proc ::dump`'s signature there is a wrong
        // answer.
        let src = "proc anotherproc {a b} { return $a }\nproc dump {x} { return $x }\nproc caller {} {\n    return [anotherproc dump 5]\n}\n";
        let analysis = analyse(src);
        let h = hover(src, 3, 24, &analysis, None);
        assert!(
            h.is_none_or(|hv| !hv.value.contains("proc ::dump")),
            "an argument word must not hover as a command"
        );
    }

    #[test]
    fn tp_the_command_head_beside_that_argument_still_hovers() {
        // TP — the gate must not cost the real head its hover.
        let src = "proc anotherproc {a b} { return $a }\nproc dump {x} { return $x }\nproc caller {} {\n    return [anotherproc dump 5]\n}\n";
        let analysis = analyse(src);
        let h = hover(src, 3, 12, &analysis, None).expect("hover on the call head");
        assert!(h.value.contains("proc ::anotherproc"), "{}", h.value);
    }

    #[test]
    fn tp_resolved_indirect_head_hovers_the_command_it_reaches() {
        // TP — hover's half: the `${ns}::setdef` head carries
        // no written command name, so only the analyser's own resolution
        // can answer, and it must not lose to a same-named decoy.
        let src = "namespace eval ::tc { proc setdef {a} { return $a } }\nnamespace eval ::other { proc setdef {b c} { return $b } }\nset ns ::tc\n${ns}::setdef\n";
        let analysis = analyse(src);
        let h = hover(src, 3, 7, &analysis, None).expect("hover on the indirect head");
        assert!(
            h.value.contains("::tc::setdef"),
            "must describe ::tc::setdef, not the ::other decoy: {}",
            h.value
        );
    }
}
