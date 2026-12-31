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

//! Completion provider.
//!
//! Wires the LSP completion surface for the three Tcl
//! completion contexts the analyser surfaces today:
//!
//! * **Variable completion** — when the cursor sits immediately
//!   after `$` (or inside a `${name}` braced reference), suggest
//!   every variable name visible in the global scope.
//! * **Proc-name completion** — at any other cursor position,
//!   suggest every user-defined `proc` name that the analyser
//!   recorded for the document.
//! * **Built-in command completion** — at the same cursor
//!   contexts as proc-name completion, also suggest every
//!   command registered in the caller-provided
//!   [`tcl_registry::CommandRegistry`].  The caller (server)
//!   threads its already-built per-dialect registry through.
//!   When no registry is provided, the completion surface
//!   degrades cleanly to the proc-only set.
//!
//! Subcommand-scoped argument-value completion: when a
//! subcommand declares `arg_values` for a positional slot
//! (e.g. `string is <class>`), the matching character classes
//! complete at that argument with `EnumValue` kind.
//!
//! Workspace-wide proc enumeration: when the caller threads a
//! [`crate::workspace_index::WorkspaceIndex`], procs defined in
//! *other* analysed documents surface in the command/proc-completion
//! fallback (deduped by label against the local set, sorted after
//! local procs / built-ins via a `C0_…` sort key, detail tagged
//! `(workspace)`).
//!
//! Trait-driven dialect arg rules: any command carrying
//! `Traits::IS_EVENT_HANDLER` triggers event-name completion
//! at word-index 1 (iRules `when EVENT`), and any command
//! carrying `Traits::INVOKES_USER_PROC` surfaces user-defined
//! proc names at word-index 1 (iRules `call PROC_NAME`).
//!
//! **Fuzzy fallback.**  Candidate filtering goes through one shared
//! helper ([`filter_candidates`]): prefix matches keep the historical
//! behaviour byte-for-byte, and when a typed fragment of two-plus
//! characters prefix-matches nothing, the closest candidates by edit
//! distance (budget and ranking shared with the analyser's "did you
//! mean…?" emitters via `tcl_compiler::text`) are offered instead —
//! capped, ranked by `(distance, name)`, and decorated
//! ([`decorate_fuzzy_items`]) so editors neither hide nor re-order
//! them.  Context-scoped lists (switches, subcommands, argument
//! values, events, scoped ops, `call` procs, variables, array
//! elements) fall back per list; the command-position response falls
//! back as a whole ([`fuzzy_command_fallback`]) only when procs,
//! built-ins, scoped heads, workspace procs, and snippets all
//! produced nothing, so a fragment that matches anything today keeps
//! today's response exactly.
//!
//! Cache + `spawn_blocking` + cached-analysis read-out ride on
//! top of this provider in `tcl-lsp-server::Backend::completion`;
//! this module is the pure-CPU computation, no I/O, no async.

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_compiler::analyser::{AnalysisResult, ProcDef, Scope};
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

use crate::definition::utf16_col_to_char_col;
use crate::definition_words::DefinitionPosition;
use tcl_dialect::model::SpecSurface;

/// LSP completion-item kind for our surface.  Keep narrow —
/// extend as richer completion is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompletionKind {
    /// Tcl variable.
    Variable,
    /// User-defined proc.
    #[default]
    Function,
    /// Enumerable argument value (e.g. a `string is <class>`
    /// character class).
    EnumValue,
    /// A context-aware code snippet.
    Snippet,
}

/// A single completion suggestion.
///
/// The subset of the LSP `CompletionItem` fields we
/// emit today: label, insert-text, kind, and an optional
/// detail line.  The detail is what the editor shows in the
/// right-hand column of the completion list (typically a
/// parameter-list summary for procs).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompletionItem {
    /// Label shown in the completion list — for variables,
    /// `$name` / `${name}`; for procs, the proc's qualified or
    /// simple name.
    pub label: String,
    /// Text to insert when the item is accepted.
    pub insert_text: String,
    /// LSP completion kind.
    pub kind: CompletionKind,
    /// Optional detail text — typically a parameter-list
    /// summary for procs / a synopsis line for built-in
    /// commands.  `None` for items without extra detail.
    pub detail: Option<String>,
    /// Optional sort key.  When `Some`, the editor uses this
    /// string instead of the label for ordering completion
    /// results.  The usage-bucket scheme:
    /// `A<tier><usage>_<name>` for user procs, `B<usage>_<name>`
    /// for built-in commands.  Lower buckets sort first.
    pub sort_text: Option<String>,
    /// When `true`, `insert_text` is a VS Code snippet (tabstops
    /// `${1:…}` / `$0`) and the server emits
    /// `InsertTextFormat.Snippet`.  Plain items leave it
    /// `false`.
    pub is_snippet: bool,
    /// Optional `filterText` — what the editor matches the typed
    /// prefix against (snippets filter on their `tcl-…` prefix,
    /// not their human label).  `None` falls back to the label.
    pub filter_text: Option<String>,
    /// Optional explicit replacement edit.  When `Some`, the editor
    /// applies `new_text` over the given single-line range (UTF-16
    /// columns on the cursor line) verbatim instead of its own
    /// word-based replacement — required so a `$`/`-` prefix isn't
    /// duplicated or dropped on accept (var / switch / array
    /// completion).
    pub text_edit: Option<CompletionEdit>,
    /// Optional documentation (rendered in the editor's completion
    /// detail pane).  Distinct from `detail` (the one-line synopsis):
    /// switches carry their option help here, built-in commands their
    /// summary.  `None` for items with no extra docs.
    pub documentation: Option<String>,
}

/// A single-line replacement edit attached to a [`CompletionItem`].
/// `start_char` / `end_char` are UTF-16 columns on the cursor's line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionEdit {
    /// Inclusive start column (UTF-16) of the replaced range.
    pub start_char: u32,
    /// Exclusive end column (UTF-16) of the replaced range.
    pub end_char: u32,
    /// Replacement text.
    pub new_text: String,
}

/// Minimum typed-fragment length (in characters) for the fuzzy
/// completion fallback.  Zero- and one-character fragments sit within
/// one edit of nearly everything, so falling back there would be
/// noise, not typo correction.
const MIN_FUZZY_FRAGMENT_CHARS: usize = 2;

/// Cap on the fuzzy-fallback suggestion list.
const MAX_FUZZY_SUGGESTIONS: usize = 8;

/// Outcome of [`filter_candidates`]: the surviving candidates, and
/// whether they came from the fuzzy fallback (fuzzy items need
/// [`decorate_fuzzy_items`] before they reach an editor).
struct FilteredCandidates<T> {
    candidates: Vec<T>,
    fuzzy: bool,
}

/// The one shared candidate filter behind every completion list.
///
/// **Prefix path** — when `partial` is empty or prefix-matches at
/// least one candidate name — keeps exactly the prefix matches, in
/// input order: byte-identical to the per-site `starts_with` filters
/// it replaced.
///
/// **Fuzzy fallback** — when nothing prefix-matches and the typed
/// fragment is at least [`MIN_FUZZY_FRAGMENT_CHARS`] characters —
/// returns the candidates within the shared "did you mean…?" edit
/// budget ([`tcl_compiler::text::scaled_max_distance`]), ranked by
/// `(distance, name)` via [`tcl_compiler::text::rank_suggestions`] and
/// capped at [`MAX_FUZZY_SUGGESTIONS`], so a typo'd fragment
/// (`lsaerch`) still offers its target (`lsearch`) instead of an
/// empty list.
fn filter_candidates<T>(
    partial: &str,
    candidates: Vec<T>,
    name_of: impl Fn(&T) -> &str,
) -> FilteredCandidates<T> {
    if partial.is_empty()
        || candidates
            .iter()
            .any(|candidate| name_of(candidate).starts_with(partial))
    {
        let mut kept = candidates;
        kept.retain(|candidate| name_of(candidate).starts_with(partial));
        return FilteredCandidates {
            candidates: kept,
            fuzzy: false,
        };
    }
    if partial.chars().count() < MIN_FUZZY_FRAGMENT_CHARS {
        return FilteredCandidates {
            candidates: Vec::new(),
            fuzzy: false,
        };
    }
    let budget = tcl_compiler::text::scaled_max_distance(partial);
    let scored: Vec<(usize, T)> = candidates
        .into_iter()
        .filter_map(|candidate| {
            let distance = tcl_compiler::text::edit_distance(partial, name_of(&candidate));
            (distance <= budget).then_some((distance, candidate))
        })
        .collect();
    let ranked = tcl_compiler::text::rank_suggestions(scored, MAX_FUZZY_SUGGESTIONS, &name_of);
    FilteredCandidates {
        fuzzy: !ranked.is_empty(),
        candidates: ranked,
    }
}

/// Decorate fuzzy-fallback items so editors keep and rank them.
///
/// Editors re-filter returned items against the typed word
/// (`filterText`, falling back to the label) with a subsequence
/// matcher that hides a fuzzy match — `lsaerch` is not a subsequence
/// of `lsearch` — so `filter_text` is pinned to the exact fragment the
/// user typed.  `sort_text` encodes the fallback rank (`F00_…`,
/// `F01_…`), preserving the `(distance, name)` order in editors that
/// re-sort: after real symbols (`A…`/`B…`/`C…`) and before snippets
/// (`Z0_…`).
fn decorate_fuzzy_items(items: &mut [CompletionItem], typed: &str) {
    for (rank, item) in items.iter_mut().enumerate() {
        item.filter_text = Some(typed.to_string());
        item.sort_text = Some(format!("F{rank:02}_{}", item.label));
    }
}

/// `items` through the shared candidate filter.
pub(crate) fn filtered_items(partial: &str, items: Vec<CompletionItem>) -> Vec<CompletionItem> {
    let FilteredCandidates {
        candidates: mut items,
        fuzzy,
    } = filter_candidates(partial, items, |item| &item.label);
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// Candidate name of an assembled completion item for fragment
/// matching: a `::`-led fragment matches the inserted (qualified)
/// name, anything else matches the label.  Procs label their simple
/// name but insert the qualified one; for every other item kind the
/// two agree, so this reproduces the historical
/// name-or-qualified-name prefix test.
fn item_match_name<'a>(item: &'a CompletionItem, partial: &str) -> &'a str {
    if partial.starts_with(':') {
        &item.insert_text
    } else {
        &item.label
    }
}

/// Convert a codepoint column on `line_text` to a UTF-16 column (for
/// LSP ranges).  The inverse of [`utf16_col_to_char_col`].
fn char_col_to_utf16(line_text: &str, char_col: usize) -> u32 {
    line_text
        .chars()
        .take(char_col)
        .map(|c| u32::try_from(c.len_utf16()).unwrap_or(1))
        .sum()
}

/// Cursor context threaded into [`switch_completion_items`] — bundled so
/// the helper stays under the argument-count budget.
#[derive(Clone, Copy)]
struct SwitchCompletionCtx<'a> {
    spec: &'a tcl_registry::CommandSpec,
    source: &'a str,
    line: u32,
    character: u32,
    word_idx: usize,
    analysis: &'a AnalysisResult,
    profile: &'static tcl_dialect::DialectProfile,
}

/// Option-flag completion for a `-<cursor>` position: resolves the
/// subcommand-scoped option table (`chan configure -<cursor>`) before
/// falling back to the command's own top-level table — an ensemble's real
/// options live on the subcommand (`SubCommand::options`), and only that
/// table is dialect-correct for a subcommand-specific option (e.g. `chan
/// configure -inputmode`, 9.0+, absent from `chan`'s own top-level table).
///
/// A two-level ensemble narrows once more: `namespace ensemble create` and
/// `namespace ensemble configure` recognise different options, so the
/// dispatch word at index 2 selects between them through
/// [`SubCommand::option_scope`]. Offering the merged set put
/// `-command` — a guaranteed `bad option` — in `configure`'s list and left
/// its readable `-namespace` out of it.
///
/// Mirrors the sub-arg-value resolution in [`context_aware_completions`].
/// Returns `None` when the resolved table has no options at all (so the
/// caller falls through to the next completion context).
fn switch_completion_items(
    ctx: &SwitchCompletionCtx<'_>,
    switch_partial: &str,
) -> Option<Vec<CompletionItem>> {
    let SwitchCompletionCtx {
        spec,
        source,
        line,
        character,
        word_idx,
        analysis,
        profile,
    } = *ctx;
    let sub = (word_idx >= 2)
        .then(|| nth_word_on_line(source, line, 1))
        .flatten()
        .and_then(|sub_name| {
            spec.resolve_subcommand_for_dialect(
                &sub_name,
                Some(crate::document_context_for_profile(profile).authoring_query()),
            )
        });
    let floor = package_version_floor(analysis, spec, profile);
    let (options, parent_surface) = match sub {
        Some(sub) => {
            // The dispatch word of a two-level ensemble, when the cursor is
            // past it — `namespace ensemble configure -⟨tab⟩` has it at
            // index 2. `None` (nothing typed there yet, or a `$var`) keeps
            // the subcommand's own, wider table.
            let next = (word_idx >= 3)
                .then(|| nth_word_on_line(source, line, 2))
                .flatten();
            let scope = sub.option_scope(
                next.as_deref(),
                Some(crate::document_context_for_profile(profile).authoring_query()),
                floor,
                spec.surface,
            );
            (scope.options, scope.surface)
        }
        None => (spec.options, spec.surface),
    };
    if options.is_empty() {
        return None;
    }
    // Replacement range spans the `-partial` already typed (dash column →
    // cursor) so the dash isn't duplicated.
    let line_text = source.split('\n').nth(line as usize).unwrap_or("");
    let cursor_col = utf16_col_to_char_col(line_text, character).min(line_text.chars().count());
    let dash_col = cursor_col.saturating_sub(switch_partial.chars().count());
    let edit = (
        char_col_to_utf16(line_text, dash_col),
        char_col_to_utf16(line_text, cursor_col),
    );
    Some(switch_completions(
        options,
        profile,
        parent_surface,
        switch_partial,
        edit,
        floor,
    ))
}

fn subcommand_arg_value_completion(
    spec: &tcl_registry::CommandSpec,
    source: &str,
    line: u32,
    word_idx: usize,
    analysis: &AnalysisResult,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    if word_idx < 2 {
        return None;
    }
    let sub_name = nth_word_on_line(source, line, 1)?;
    let sub = spec.resolve_subcommand(&sub_name)?;
    let sub_arg_idx = u8::try_from(word_idx - 2).unwrap_or(u8::MAX);
    if sub.arg_values_at(sub_arg_idx).is_empty() {
        return None;
    }
    let floor = package_version_floor(analysis, spec, profile);
    Some(arg_value_completions_from(
        sub.available_arg_values_at(sub_arg_idx, floor),
        partial,
    ))
}

/// Registry-driven, context-aware completion: switch / event-name /
/// user-proc / subcommand / arg-value suggestions resolved from the
/// surrounding command's [`CommandRegistry`] spec.  Returns `None` when the
/// cursor isn't inside a recognised command context (so the caller falls
/// through to plain command + proc completion).
/// The `(receiver, is_dollar)` pair a command head presents to the
/// method-completion gate: a `$var` or `$arr(key)` holding an object, a
/// bracketed call that returns one, or a plain bareword instance-command name
/// (a Tk widget path, or `CLASS create NAME`).
pub(crate) fn dispatch_receiver_of(
    cmd: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<(String, bool)> {
    let config = LexerConfig::from_grammar(profile.grammar);
    if cmd.starts_with('$') {
        let name = tcl_syntax::naming::var_reference(cmd);
        return (tcl_lexer::whole_var_ref(cmd, config).is_some() && !name.contains(['$', '[']))
            .then(|| (name.to_owned(), true));
    }
    let is_call =
        tcl_compiler::value_shapes::parse_command_substitution_with_config(cmd, config).is_some();
    (is_call || !cmd.is_empty() && !cmd.contains(['$', '['])).then(|| (cmd.to_owned(), false))
}

/// The head of the command whose first argument the cursor is on, at any
/// depth of `[…]` and braces.
fn method_word_receiver(
    source: &str,
    line: u32,
    character: u32,
    profile: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Option<String> {
    crate::signature_help::command_context_with_args(source, line, character, profile, registry)
        .filter(|(_, _, argument)| *argument == 0)
        .map(|(head, _, _)| head)
}

fn context_aware_completions(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    if let Some(items) =
        property_option_completions(source, (line, character), analysis, registry, profile)
    {
        return Some(items);
    }
    let (cmd, word_idx) = command_context_on_line(source, line, character)?;

    // `$obj <method>` / `.w <subcommand>` — when the command head is an
    // instance variable *or* a bareword instance-command name (a Tk widget
    // path, or `CLASS create NAME`) whose class is known, complete the
    // methods/subcommands callable on it.  Checked before the registry
    // lookup because neither `$obj` nor a bareword widget path is itself a
    // registered command.  `receiver_instance_class` applies the same
    // bareword-vs-`$var` gate go-to-definition/hover already use — a bare
    // name only resolves when it was actually bound by a create call
    // (`created_instance_commands`), not merely because some unrelated
    // variable of the same name happens to hold an object elsewhere.
    let line_index = tcl_lexer::LineIndex::new(source);
    if let Some(cmd) = method_word_receiver(source, line, character, profile, registry)
        && let Some((recv, is_dollar)) = dispatch_receiver_of(&cmd, profile)
        && let Some((class_q, bucket)) = crate::definition::receiver_class_and_bucket_at(
            analysis,
            &recv,
            is_dollar,
            crate::definition::byte_offset_at(&line_index, source, line, character),
        )
    {
        // Per-object member state layers over the class chain in real
        // dispatch order: per-object members offered first,
        // an unexport masks, a later export revives.
        let object_state =
            crate::definition::object_member_state_at(analysis, source, &recv, line, character);
        if let Some(items) = method_completions(
            analysis,
            registry,
            class_q,
            bucket,
            partial,
            object_state,
            profile,
        ) {
            return Some(items);
        }
    }

    // Inside a scoped command environment (a `report::defstyle` style script):
    // the ensemble operations of a scoped command (`top ` → `set`/`get`/`enable`
    // /…) complete at word index 1.  Checked before the registry lookup because
    // a scoped head (`top`) is not a registered command.
    if word_idx == 1
        && let Some(env) = scoped_env_at(analysis, source, line, character, &line_index)
        && let Some(scoped) = env.command(&cmd)
        && !scoped.subcommands.is_empty()
    {
        return Some(scoped_op_completions(scoped, partial));
    }

    let offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    let Some((_, spec)) = crate::command_head::spec_at(registry, &cmd, analysis, offset) else {
        return continued_switch_completions(
            source, line, character, analysis, registry, partial, profile,
        );
    };

    // Switch completion fires when the identifier
    // partial is preceded by a literal `-` on the
    // line.  `word_partial_at_position` stops at the
    // dash (it's not an identifier char), so detect
    // the dash here and rebuild the switch partial.
    if let Some(switch_partial) = switch_partial_at_position(source, line, character, partial)
        && let Some(items) = switch_completion_items(
            &SwitchCompletionCtx {
                spec,
                source,
                line,
                character,
                word_idx,
                analysis,
                profile,
            },
            &switch_partial,
        )
    {
        return Some(items);
    }
    // iRules `when EVENT { body }`: when the cursor is
    // typing the first argument of an event-handler
    // command, enumerate the known event names from the
    // shared event registry.
    if word_idx == 1 && spec.traits.contains(tcl_registry::Traits::IS_EVENT_HANDLER) {
        return Some(event_name_completions(partial));
    }
    // iRules `call PROC_NAME ?ARGS?`: when the cursor
    // is typing the first argument of an
    // `INVOKES_USER_PROC` command (today only `call`
    // in iRules), surface user-defined proc names —
    // and only those, not built-in commands.
    if word_idx == 1
        && spec
            .traits
            .contains(tcl_registry::Traits::INVOKES_USER_PROC)
    {
        return Some(invoked_proc_completions(analysis, partial));
    }
    if word_idx == 1 && !spec.subcommands.is_empty() {
        return Some(subcommand_completions(spec, analysis, profile, partial));
    }
    // Second-level subcommand completion — the word after a two-level
    // ensemble's first-level subcommand (`info object <op>`, `info class
    // <op>`).  The first-level word is at index 1; offer its declared
    // `sub_subcommands` at index 2.
    if word_idx == 2
        && let Some(sub_name) = nth_word_on_line(source, line, 1)
        && let Some(sub) = spec.resolve_subcommand(&sub_name)
        && !sub.sub_subcommands.is_empty()
    {
        let floor = package_version_floor(analysis, spec, profile);
        return Some(sub_subcommand_completions(
            crate::document_context_for_profile(profile)
                .available_sub_subcommands(spec, sub, floor),
            partial,
        ));
    }
    // Subcommand argument-value completion — e.g.
    // `string is <class>`.  When the cursor is at
    // word-index ≥ 2 of a command whose subcommand
    // (the word at index 1) declares enumerable
    // values for that sub-arg position, list them.
    if let Some(items) =
        subcommand_arg_value_completion(spec, source, line, word_idx, analysis, partial, profile)
    {
        return Some(items);
    }
    if let Some(items) =
        option_value_completion(spec, source, line, word_idx, analysis, partial, profile)
    {
        return Some(items);
    }
    if let Some(items) =
        command_arg_value_completion(spec, source, line, word_idx, analysis, partial, profile)
    {
        return Some(items);
    }
    None
}

/// Options for a command written over several lines (`test a b -body {` …
/// `} -re<cursor>`), whose head is not on the cursor's own line.
fn continued_switch_completions(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let switch_partial = switch_partial_at_position(source, line, character, partial)?;
    let line_index = tcl_lexer::LineIndex::new(source);
    let offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    let at = crate::cursor_command::command_at(source, offset as usize, registry, profile)?;
    let (_, spec) = crate::command_head::spec_at(registry, &at.head, analysis, offset)?;
    if at.word == 0 || !spec.subcommands.is_empty() {
        return None;
    }
    switch_completion_items(
        &SwitchCompletionCtx {
            spec,
            source,
            line,
            character,
            word_idx: at.word,
            analysis,
            profile,
        },
        &switch_partial,
    )
}

/// Option-value completion — when the word immediately before the cursor is a
/// value-taking option that declares an enumerable value set, offer those
/// values (e.g. `button .b -relief <cursor>` → flat|raised|…).  Matches by
/// name or alias; arity-`One` covered (the value follows the switch).
fn option_value_completion(
    spec: &tcl_registry::CommandSpec,
    source: &str,
    line: u32,
    word_idx: usize,
    analysis: &AnalysisResult,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    if word_idx < 2 {
        return None;
    }
    let prev = nth_word_on_line(source, line, word_idx - 1)?;
    if !prev.starts_with('-') {
        return None;
    }
    let opt = spec
        .options
        .iter()
        .chain(spec.command_forms.iter().flat_map(|f| f.options.iter()))
        .find(|o| o.matches(prev.as_str()))?;
    // A value a later package release introduced (or retired) is not offered
    // against an older floor — the same gate the switch names themselves get.
    let floor = package_version_floor(analysis, spec, profile);
    let values: Vec<&tcl_registry::ArgValue> = opt
        .value_values()
        .iter()
        .filter(|value| value.available_for_version(floor))
        .collect();
    if !values.is_empty() {
        return Some(arg_value_completions_from(values, partial));
    }
    // A boolean-valued option has no enumerable `values` — Tcl accepts every
    // spelling `abbrev::boolean_table` resolves, prefixes included, which a
    // closed set cannot express. The registry says so with
    // `ArgRole::Boolean`, and the vocabulary comes from the one place that
    // models it.
    opt.value_is_boolean()
        .then(|| boolean_value_completions(partial))
}

/// Command-level positional arg-value completion — the bareword value sets
/// declared directly on the command (not a subcommand).  Covers iRules `when
/// EVENT timing enable|disable` and `HTTP::respond <status>
/// content|noserver|version`.  The argument index is the 0-based position
/// after the command name (`word_idx - 1`).
fn command_arg_value_completion(
    spec: &tcl_registry::CommandSpec,
    source: &str,
    line: u32,
    word_idx: usize,
    analysis: &AnalysisResult,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    if word_idx < 1 {
        return None;
    }
    let arg_idx = u8::try_from(word_idx - 1).unwrap_or(u8::MAX);
    // `when`'s keyword tail carries an enumerable value slot only after the
    // `timing` keyword (the `priority` keyword takes a numeric argument).
    // Even-index value slots are gated on the preceding literal being
    // `timing`.
    if spec.traits.contains(tcl_registry::Traits::IS_EVENT_HANDLER)
        && arg_idx >= 2
        && nth_word_on_line(source, line, word_idx - 1).as_deref() != Some("timing")
    {
        return None;
    }
    // Both version gates apply: the value's own lifecycle and any
    // command-level `versioned_arg_values` entry naming it, so a literal a
    // later package release introduced (or retired) is not offered against an
    // older floor.
    let floor = package_version_floor(analysis, spec, profile);
    let values = spec.available_arg_values_at(arg_idx, floor);
    (!values.is_empty()).then(|| arg_value_completions_from(values, partial))
}

/// [`completions`]'s `$var` / `${var}` trigger branch, split out so the
/// parent function stays under the line-count lint. `None` when the cursor
/// isn't on a variable trigger — the caller falls through to the rest of the
/// completion pipeline.
fn variable_trigger_completions(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    config: LexerConfig,
) -> Option<Vec<CompletionItem>> {
    let (_, partial) = variable_trigger(source, line, character, config)?;
    Some(variable_completions(
        source,
        line,
        character,
        &analysis.global_scope,
        &partial,
        config,
        analysis.ns_var_global_fallback(),
    ))
}

/// The commands and `expr` functions that the registry knows at a position.
fn registry_completions(
    at: crate::definition_words::DefinitionPosition<'_>,
    line_index: &tcl_lexer::LineIndex,
    partial: &str,
    usage: &FxHashMap<String, usize>,
) -> Vec<CompletionItem> {
    let crate::definition_words::DefinitionPosition {
        source,
        line,
        character,
        analysis,
        registry,
        profile,
        ..
    } = at;
    let mut items = Vec::new();
    // Inside an `expr` expression argument the bare `expr` math functions are
    // in scope; without them `expr {si` surfaces only unrelated
    // `simulation::*` procs.
    // The context test is registry-driven (`ArgRole::Expr`); see
    // `crate::expr_context`.
    if crate::expr_context::expr_arg_context_at(source, line, character, line_index, registry) {
        items.extend(math_function_completions(registry, profile, partial));
    }
    // Tk commands are dialect-gated to Tcl/`tk` already, but they are also
    // only *present* once the Tk package is loaded — the `tk` dialect (a
    // `wish` document) or a `package require Tk` in this file.  Without
    // that, a plain `.tcl` script must not be offered `button`/`pack`/… .
    // Both halves are placement facts — the
    // environment ships Tk ambient (`wish`), or this document required
    // it. No `SpecSurface` bit and no environment *name* is consulted.
    let tk_loaded = tk_is_loaded(analysis, profile);
    let oo_frame = oo_frame_at(analysis, source, line, character, line_index);
    items.extend(builtin_completions(
        registry, profile, partial, usage, tk_loaded, analysis, oo_frame,
    ));
    items
}

fn tk_is_loaded(analysis: &AnalysisResult, dialect: &'static tcl_dialect::DialectProfile) -> bool {
    crate::document_context_for_dialect(dialect.name).ambient_package("Tk")
        || analysis.package_requires.iter().any(|req| req.name == "Tk")
}

/// The first `definition_words` of `items` hide the commands of the same name.
fn hide_commands_behind(items: &mut Vec<CompletionItem>, definition_words: usize) {
    if definition_words == 0 {
        return;
    }
    let commands = items.split_off(definition_words);
    let hidden: FxHashSet<String> = items.iter().map(|item| item.label.clone()).collect();
    items.extend(
        commands
            .into_iter()
            .filter(|item| !hidden.contains(&item.label)),
    );
}

/// The methods or subcommands the command at the cursor dispatches to.
///
/// `my ` / `[self] ` / `callback ` inside a method body: the head is the
/// object's own dispatch. Like a nested ensemble, it is found from the command
/// at the cursor, not from the line's first word.
fn dispatch_completions(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let at = (source, line, character);
    self_dispatch_completions(at, analysis, registry, partial, profile).or_else(|| {
        let index = tcl_lexer::LineIndex::new(source);
        let offset = crate::definition::byte_offset_at(&index, source, line, character);
        nested_subcommand_completions(source, offset, analysis, registry, partial, profile).or_else(
            || operation_value_completions(source, offset, analysis, registry, partial, profile),
        )
    })
}

/// The words of a fixed set that an operation of an ensemble takes first
/// (`info object isa class`), wherever the command is written.
fn operation_value_completions(
    source: &str,
    offset: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    // A cheap reading of the text first: most positions stop here.
    let (before, _) = crate::expr_context::command_words_at(source, offset as usize)?;
    if before.len() != 3 {
        return None;
    }
    let words = crate::cursor_command::words_at(source, offset as usize, registry, profile)?;
    let [head, args @ .., _] = words.as_slice() else {
        return None;
    };
    let qualified = tcl_compiler::naming::qualify("::", head);
    if args.len() != 2 || analysis.all_procs.contains_key(&qualified) {
        return None;
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let values = registry.operation_values(head, &args);
    (!values.is_empty()).then(|| arg_value_completions_from(values.iter().collect(), partial))
}

/// Compute completions for a position in `source`.
///
/// `analysis` is the pre-computed analyser result; the caller
/// (server) is expected to cache it.  `registry`, when `Some`,
/// extends proc-name completion with built-in command names —
/// every command registered in the caller's dialect-aware
/// registry surfaces at the same cursor contexts.  Returns an
/// empty vector when there is no useful suggestion (delimiter
/// run, EOF, etc.).
///
/// The trigger contexts checked in order:
///
/// 1. **Variable trigger** (`$prefix` / `${prefix}`) — short-
///    circuits to global-scope variable names.
/// 2. **Switch completion** — when the partial starts with `-`
///    and the surrounding command's spec declares matching
///    options.  Requires `registry`.
/// 3. **Subcommand completion** — when the cursor is at word
///    index 1 (i.e. the first argument of a command) and the
///    surrounding command's spec declares subcommands.
///    Requires `registry`.
/// 4. **Command + proc completion** — default fallback:
///    user-defined procs from `analysis.all_procs`, plus all
///    built-in commands the `registry` knows about.
#[must_use]
pub fn completions(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    workspace: Option<&crate::workspace_index::WorkspaceIndex>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<CompletionItem> {
    let var_config = LexerConfig::from_grammar(dialect.grammar);
    if let Some(items) = variable_trigger_completions(source, line, character, analysis, var_config)
    {
        return items;
    }
    if let Some(registry) = registry
        && let Some(items) =
            crate::test_symbol::completions(source, line, character, analysis, registry, Vec::new)
    {
        return items;
    }
    let partial = word_partial_at_position(source, line, character);
    // Shared by the position lookups below instead of each rebuilding its own.
    let line_index = tcl_lexer::LineIndex::new(source);
    // Canonicalise once so every dialect-sensitive path below agrees on the
    // interned profile identity, including legacy iRules aliases.
    let profile = dialect;

    if let Some(registry) = registry
        && let Some(items) = dispatch_completions(
            source, line, character, analysis, registry, &partial, profile,
        )
    {
        return items;
    }

    // Switch, subcommand and event-name completions.
    // All three require the caller-provided registry to look up
    // the surrounding command's spec.  Without a registry we
    // can't tell which switches / subcommands / events are valid,
    // so fall through to plain command + proc completion.
    if let Some(registry) = registry
        && let Some(items) = context_aware_completions(
            source, line, character, analysis, registry, &partial, profile,
        )
    {
        return items;
    }

    // A command position inside a definition body — including the root of a
    // document whose dialect declares a document grammar — has a *closed*
    // vocabulary: exactly that grammar's members. Offering the whole registry
    // there put `hostname` at the top level of a `.sslictcl` document and the
    // members of unrelated blocks inside an `hsts { … }`. The grammar, the
    // nesting rule, and the root answer are all registry data; this consumer
    // names no dialect and no declaration.
    if let Some(registry) = registry
        && let Some(grammar) =
            definition_grammar_at_position(source, line, character, &line_index, registry, profile)
    {
        return grammar_member_completions(grammar, &partial, registry);
    }

    let definition = registry.map(|registry| crate::definition_words::DefinitionPosition {
        source,
        line,
        character,
        offset: crate::definition::byte_offset_at(&line_index, source, line, character),
        analysis,
        registry,
        profile,
    });
    if let Some(items) =
        definition.and_then(|at| crate::definition_words::definition_operand_items(at, &partial))
    {
        return items;
    }

    let usage = document_usage_counts(analysis);
    let mut items = definition.map_or_else(Vec::new, |at| {
        crate::definition_words::definition_word_items(at, &partial)
    });
    let definition_words = items.len();
    items.extend(proc_completions(analysis, &partial, &usage));
    if let Some(at) = definition {
        items.extend(registry_completions(at, &line_index, &partial, &usage));
    }
    hide_commands_behind(&mut items, definition_words);
    // Inside a scoped command environment (a `report::defstyle` style script),
    // offer its command heads (`top`, `data`, `columns`, …) alongside the
    // ordinary command/proc set — a style body uses both scoped and core
    // commands.  Deduped by label so a scoped name never doubles a core one.
    add_scoped_commands(
        &mut items,
        scoped_env_at(analysis, source, line, character, &line_index),
        &partial,
    );
    if let Some(index) = workspace {
        add_workspace_procs(&mut items, index, &partial);
    }

    // Context-aware snippet templates (`tcl-proc`, `tcl-if`,
    // …).  Only the command-position fallback reaches here (the
    // variable / switch / subcommand contexts returned earlier), so
    // snippets never pollute `$var` or `-option` completion.  Their
    // `Z0_…` sort key keeps them below real symbols, and the prefix
    // filter means they only surface once the user types `tcl-…`.
    let scope_vars: Vec<String> = analysis.global_scope.variables.keys().cloned().collect();
    let snippet_partial = snippet_partial_at_position(source, line, character);
    // `current_event` / `file_events` drive the iRules event templates'
    // top-level guard and duplicate-event decline. Only the canonical iRules
    // profile carries those templates, including its accepted aliases.
    let (current_event, file_events) = if profile.is_irules() {
        let facts = crate::irules_context::EventHandlerFacts::for_profile(source, profile);
        (facts.enclosing_event(line), facts.file_events())
    } else {
        (None, Vec::new())
    };
    items.extend(crate::snippets::snippet_completions(
        &crate::snippets::SnippetContext {
            profile,
            indent_unit: "    ",
            scope_vars: &scope_vars,
            partial: &snippet_partial,
            current_event: current_event.as_deref(),
            file_events: &file_events,
        },
    ));
    // Response-level fuzzy fallback — only when nothing at all matched
    // the fragment, so any fragment that matches something today keeps
    // today's response byte-for-byte.
    if items.is_empty() {
        items = fuzzy_command_fallback(
            source,
            line,
            character,
            analysis,
            registry,
            dialect,
            &line_index,
        );
    }
    items
}

/// Add the procs of the other analysed documents. A label `items` already has
/// is left out, so the current document's procs and any same-named workspace
/// proc don't double up.
fn add_workspace_procs(
    items: &mut Vec<CompletionItem>,
    index: &crate::workspace_index::WorkspaceIndex,
    partial: &str,
) {
    let present: FxHashSet<String> = items.iter().map(|i| i.label.clone()).collect();
    let mut ws: Vec<&crate::workspace_index::WorkspaceProc> = index.procs_matching(partial, "");
    // Stable, name-sorted order so cross-doc results don't
    // jitter between requests.
    ws.sort_unstable_by(|a, b| a.qualified_name.cmp(&b.qualified_name));
    let mut seen_ws: FxHashSet<String> = FxHashSet::default();
    for proc in ws {
        if present.contains(&proc.name) || !seen_ws.insert(proc.name.clone()) {
            continue;
        }
        items.push(CompletionItem {
            label: proc.name.clone(),
            insert_text: proc.qualified_name.clone(),
            kind: CompletionKind::Function,
            detail: Some(workspace_proc_detail(proc)),
            // Sort cross-document procs after local procs
            // (`A…`) and built-ins (`B…`): `C0_<name>`.
            sort_text: Some(format!("C0_{}", proc.name)),
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        });
    }
}

/// Detail line for a workspace (cross-document) proc
/// completion — a param-count summary plus a marker so the
/// user can tell it comes from another file.
fn workspace_proc_detail(proc: &crate::workspace_index::WorkspaceProc) -> String {
    let params = if proc.param_count == 1 {
        "1 param".to_string()
    } else {
        format!("{} params", proc.param_count)
    };
    format!("{params} (workspace)")
}

/// Variable-trigger detection — `$prefix` or `${prefix}`.
///
/// Returns `Some((trigger_kind, partial))` where `trigger_kind`
/// is `'$'` for plain `$` triggers and `'{'` for `${name}`
/// braced triggers.  Returns `None` when the cursor is not in
/// a variable-completion context.
///
/// The nearest `$` left of the cursor opens the reference being typed when
/// [`tcl_lexer::var_ref_extent`], reading the line up to the cursor, still
/// has the reference open at the cursor: a bare name running to it, an
/// unclosed `${…` or an unclosed `$name(…` index. The partial is the name, or
/// `name(index` for an array reference, which `variable_completions`
/// splits on the `(`.
fn variable_trigger(
    source: &str,
    line: u32,
    character: u32,
    config: LexerConfig,
) -> Option<(char, String)> {
    let line_text = source.split('\n').nth(line as usize)?;
    let before = &line_text[..crate::hover::cursor_byte(line_text, character)];
    let dollar = before.rfind('$')?;
    let Some(extent) = tcl_lexer::var_ref_extent(before.as_bytes(), dollar, config) else {
        // A `$` the cursor sits right after opens an empty partial.
        return (dollar + 1 == before.len()).then(|| ('$', String::new()));
    };
    let open_to_cursor = extent
        .index
        .as_ref()
        .map_or(extent.name.end, |index| index.end)
        == before.len();
    if extent.braced {
        return open_to_cursor.then(|| ('{', extent.name_in(before).to_owned()));
    }
    open_to_cursor.then(|| ('$', before[extent.name.start..].to_owned()))
}

/// Word-partial extraction for proc-name completion.
///
/// Returns the run of identifier-like chars immediately to the
/// left of the cursor (the "partial" the user has typed so far).
fn word_partial_at_position(source: &str, line: u32, character: u32) -> String {
    let Some(line_text) = source.split('\n').nth(line as usize) else {
        return String::new();
    };
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let mut start = col;
    while start > 0
        && (chars[start - 1].is_alphanumeric()
            || chars[start - 1] == '_'
            || chars[start - 1] == ':')
    {
        start -= 1;
    }
    chars[start..col].iter().collect()
}

/// Like [`word_partial_at_position`] but also treats `-` as a word
/// character, so a `tcl-…` snippet prefix is captured whole.
fn snippet_partial_at_position(source: &str, line: u32, character: u32) -> String {
    let Some(line_text) = source.split('\n').nth(line as usize) else {
        return String::new();
    };
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let mut start = col;
    while start > 0 && (chars[start - 1].is_alphanumeric() || matches!(chars[start - 1], '_' | '-'))
    {
        start -= 1;
    }
    chars[start..col].iter().collect()
}

/// `true` when offering `$<name>` / `${<name>}` would round-trip back to
/// the runtime variable — i.e. the raw scope key carries no `}` / `\` /
/// newline that the brace parser couldn't reproduce.  The full
/// backslash analysis isn't needed: a name with a `\` or `}` is dropped
/// from the suggestion set, which is what the
/// `omits_unsubstitutable_brace_names` case requires.
fn var_is_substitutable(name: &str) -> bool {
    !name.contains('}') && !name.contains('\\') && !name.contains('\n')
}

/// `::`-qualify a global variable name reached from a local (proc / nested
/// namespace) context; leave already-qualified names and locals untouched.
/// `qualify_globals` is the set of root-scope names that need it (`None` at
/// global scope, where bare names are correct).
fn qualified_var_name(name: &str, qualify_globals: Option<&FxHashSet<String>>) -> String {
    match qualify_globals {
        Some(globals) if globals.contains(name) && !name.starts_with("::") => format!("::{name}"),
        _ => name.to_owned(),
    }
}

fn variable_completions(
    source: &str,
    line: u32,
    character: u32,
    scope: &Scope,
    partial: &str,
    config: LexerConfig,
    ns_global_fallback: bool,
) -> Vec<CompletionItem> {
    let line_text = source.split('\n').nth(line as usize).unwrap_or("");
    let cursor = crate::hover::cursor_byte(line_text, character);

    // Locate the `$` that opens this reference (scan left from the cursor)
    // and read the whole reference from it, so the edit replaces the whole
    // token: a `${…}` to its closing `}` (or the line end when unclosed), a
    // bare name to its end.
    let dollar = line_text[..cursor].rfind('$');
    let extent = dollar.and_then(|d| tcl_lexer::var_ref_extent(line_text.as_bytes(), d, config));
    let has_open_brace = extent.as_ref().is_some_and(|e| e.braced);
    let end = extent.as_ref().map_or(cursor, |e| {
        if e.braced { e.end } else { e.name.end }.max(cursor)
    });
    let utf16_at = |byte: usize| crate::definition::utf16_len(&line_text[..byte]);
    let edit_start = dollar.map(utf16_at);
    let edit_end = utf16_at(end);

    let line_index = tcl_lexer::LineIndex::new(source);
    let byte_offset = crate::definition::byte_offset_at(&line_index, source, line, character);

    // Array-element completion: `$arr(` / `$arr(prefix` — offer the recorded
    // indices of `arr` as `$arr(index)`.  A `(` in the partial always
    // resolves here (to suggestions or an empty list); it never falls
    // through to plain-name completion.
    if partial.contains('(') {
        // Extend the replace range to swallow the `)` that closes this array
        // reference, but only when the reference really closes. When it is
        // unclosed (`$arr(k more stuff`), extending ran to end-of-line, so
        // accepting a completion deleted the trailing text; leave the range at
        // the cursor instead (issue 181).
        let arr_end = extent
            .as_ref()
            .filter(|e| e.index.as_ref().is_some_and(|i| i.end < line_text.len()))
            .map_or(end, |e| e.end);
        return array_element_completions(
            scope,
            byte_offset,
            partial,
            edit_start.map(|start| (start, utf16_at(arr_end))),
            ns_global_fallback,
        );
    }

    // Scope-aware: union of variables visible at the cursor (innermost scope
    // first, then enclosing scopes up to the global root).
    let names = visible_substitutable_names(scope, byte_offset, partial);

    // Inside a proc / nested namespace, a global variable is only reachable
    // via its `::`-qualified name (a bare `$foo` there is a local / namespace
    // lookup), so qualify global-origin names — `foo-bar` → `::foo-bar`.
    let qualify_globals = crate::definition::global_vars_needing_qualification(
        scope,
        byte_offset,
        ns_global_fallback,
    );

    let edit = VarEdit {
        start: edit_start,
        end: edit_end,
        has_open_brace,
    };
    let mut items = Vec::new();
    push_local_var_items(&mut items, names, qualify_globals.as_ref(), edit);
    // Cross-namespace candidates — variables in *other* namespaces, offered in
    // fully-qualified `::ns::var` form (vars in the cursor's own namespace
    // chain are already above as bare names).
    push_cross_namespace_vars(&mut items, scope, byte_offset, partial, edit);
    if !items.is_empty() {
        return items;
    }

    // Fuzzy fallback for the whole variable response: nothing
    // prefix-matched the fragment, so re-enumerate every candidate
    // (local and cross-namespace) and offer the closest names.
    let mut universe = Vec::new();
    push_local_var_items(
        &mut universe,
        visible_substitutable_names(scope, byte_offset, ""),
        qualify_globals.as_ref(),
        edit,
    );
    push_cross_namespace_vars(&mut universe, scope, byte_offset, "", edit);
    let FilteredCandidates {
        candidates: mut fallback,
        fuzzy,
    } = filter_candidates(partial, universe, |item| {
        item.label.strip_prefix('$').unwrap_or(&item.label)
    });
    if fuzzy {
        // The on-screen fragment (sigil included) — the text editors
        // match the replaced range against.
        let typed = if has_open_brace {
            format!("${{{partial}")
        } else {
            format!("${partial}")
        };
        decorate_fuzzy_items(&mut fallback, &typed);
    }
    fallback
}

/// Sorted, deduplicated variable names visible at `byte_offset` that
/// start with `partial` and survive the substitutability check.
fn visible_substitutable_names(scope: &Scope, byte_offset: u32, partial: &str) -> Vec<String> {
    let mut names: Vec<String> = crate::definition::visible_variable_names(scope, byte_offset)
        .into_iter()
        .filter(|n| n.starts_with(partial) && var_is_substitutable(n))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Append `$name` / `${name}` items for `names` (already sorted and
/// deduplicated), `::`-qualifying globals reached from a local
/// context and forcing the `${…}` form when the user already typed
/// `${` or the bare `$name` syntax can't carry the name (hyphens,
/// dots, …).
fn push_local_var_items(
    items: &mut Vec<CompletionItem>,
    names: Vec<String>,
    qualify_globals: Option<&FxHashSet<String>>,
    edit: VarEdit,
) {
    for name in names {
        // `::`-qualify a global reached from a local context; leave already
        // qualified names and locals untouched.
        let qname = qualified_var_name(&name, qualify_globals);
        let use_brace = edit.has_open_brace || !tcl_syntax::naming::is_bare_var_name(&qname);
        let new_text = if use_brace {
            format!("${{{qname}}}")
        } else {
            format!("${qname}")
        };
        let text_edit = edit.start.map(|start_char| CompletionEdit {
            start_char,
            end_char: edit.end,
            new_text: new_text.clone(),
        });
        items.push(CompletionItem {
            label: format!("${qname}"),
            insert_text: new_text,
            kind: CompletionKind::Variable,
            detail: None,
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit,
            documentation: None,
        });
    }
}

/// Edit-range + brace-form parameters shared by the variable-name builders.
#[derive(Clone, Copy)]
struct VarEdit {
    start: Option<u32>,
    end: u32,
    has_open_brace: bool,
}

/// Append fully-qualified `::ns::var` candidates from namespaces outside the
/// cursor's own lexical chain, deduped against the labels already in `items`.
fn push_cross_namespace_vars(
    items: &mut Vec<CompletionItem>,
    scope: &Scope,
    byte_offset: u32,
    partial: &str,
    edit: VarEdit,
) {
    let mut seen: FxHashSet<String> = items.iter().map(|i| i.label.clone()).collect();
    let chain = crate::definition::lexical_namespace_chain(scope, byte_offset);
    let mut qnames = crate::definition::cross_namespace_qualified_vars(scope, &chain);
    qnames.sort_unstable();
    qnames.dedup();
    for qname in qnames {
        if !qname.starts_with(partial) || !var_is_substitutable(&qname) {
            continue;
        }
        let label = format!("${qname}");
        if !seen.insert(label.clone()) {
            continue;
        }
        let use_brace = edit.has_open_brace || !tcl_syntax::naming::is_bare_var_name(&qname);
        let new_text = if use_brace {
            format!("${{{qname}}}")
        } else {
            format!("${qname}")
        };
        let text_edit = edit.start.map(|start_char| CompletionEdit {
            start_char,
            end_char: edit.end,
            new_text: new_text.clone(),
        });
        items.push(CompletionItem {
            label,
            insert_text: new_text,
            kind: CompletionKind::Variable,
            detail: Some("namespace variable".to_string()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit,
            documentation: None,
        });
    }
}

/// Build `$arr(index)` completions for the recorded indices of `arr` when
/// the partial contains `(`.  Always returns (suggestions or empty) —
/// matching the original short-circuit semantics for array-element context.
fn array_element_completions(
    scope: &Scope,
    byte_offset: u32,
    partial: &str,
    edit: Option<(u32, u32)>,
    ns_global_fallback: bool,
) -> Vec<CompletionItem> {
    // The caller dispatches here exactly when `partial` contains a `(`.
    let Some(paren) = partial.find('(') else {
        return Vec::new();
    };
    let arr_name = partial[..paren].trim_start_matches('{');
    let elem_prefix = &partial[paren + 1..];
    let Some(arr_def) = crate::definition::lookup_var_in_scope_chain(
        scope,
        byte_offset,
        arr_name,
        ns_global_fallback,
    ) else {
        return Vec::new();
    };
    if arr_def.array_indices.is_empty() || !tcl_syntax::naming::is_bare_var_name(arr_name) {
        return Vec::new();
    }
    let valid: Vec<&String> = arr_def
        .array_indices
        .iter()
        .filter(|elem| !elem.is_empty() && !elem.contains(')'))
        .collect();
    let FilteredCandidates {
        candidates: elems,
        fuzzy,
    } = filter_candidates(elem_prefix, valid, |elem| elem.as_str());
    let mut items = Vec::new();
    for elem in elems {
        let new_text = format!("${arr_name}({elem})");
        let text_edit = edit.map(|(start_char, end_char)| CompletionEdit {
            start_char,
            end_char,
            new_text: new_text.clone(),
        });
        items.push(CompletionItem {
            label: format!("${arr_name}({elem})"),
            insert_text: new_text,
            kind: CompletionKind::Variable,
            detail: None,
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit,
            documentation: None,
        });
    }
    if fuzzy {
        // The on-screen fragment runs from the `$` to the cursor (the
        // partial spans `arr(prefix`), sigil included.
        decorate_fuzzy_items(&mut items, &format!("${partial}"));
    } else {
        items.sort_by(|a, b| a.label.cmp(&b.label));
    }
    items
}

/// Determine the surrounding command's name and the cursor's
/// word index on the current line.  Returns `(command,
/// word_index)` where `word_index` is the 0-based position of
/// the cursor (0 = typing the command name, 1 = typing the
/// first argument, etc.).
///
/// **Single-line context only.**  Continuation lines, embedded
/// `[…]` / `{…}` token nesting, and `;` command separators are
/// not handled here.  The single-line approach covers the common
/// editor cases (cursor on the same logical line as the
/// command head) and shares its shape with the single-line
/// helper in [`crate::signature_help`].
fn command_context_on_line(source: &str, line: u32, character: u32) -> Option<(String, usize)> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let prefix: String = chars[..col].iter().collect();

    // Tokenise on whitespace.  The first token is the command;
    // the count of subsequent tokens (adjusted for whether the
    // cursor sits mid-token) gives the word index.
    let tokens: Vec<&str> = prefix.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let command = tokens[0].to_owned();

    // If the prefix ends with whitespace the cursor is *between*
    // tokens — at the start of a fresh word.  Otherwise the
    // cursor is inside the last token.
    let ends_in_space = prefix.ends_with(|c: char| c.is_whitespace());
    let word_index = if ends_in_space {
        tokens.len()
    } else {
        tokens.len().saturating_sub(1)
    };
    Some((command, word_index))
}

/// How the command immediately before the cursor reaches the current object,
/// when it is one of the object's own dispatch spellings — `my` (the registry's
/// self-dispatch keyword), a `callback` / `mymethod` prefix builder, or the
/// `[self]` receiver — each read off the registry, never the literal.
fn self_dispatch_reach(
    head: &str,
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<tcl_registry::definer::MethodReach> {
    use tcl_registry::definer::MethodReach;
    if head.starts_with('[') {
        return crate::definition::is_self_receiver_call(
            head,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        )
        .then_some(MethodReach::ObjectCommand);
    }
    if crate::definition::method_dispatch_keyword_in(profile, head)
        == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
        || registry.get(head).is_some_and(|spec| {
            spec.traits
                .contains(tcl_registry::Traits::BUILDS_SELF_METHOD_PREFIX)
        })
    {
        return Some(MethodReach::SelfDispatch);
    }
    None
}

/// The command word (`my`, `[self]`, `callback`) directly before the word
/// being completed, when it sits at a command position — the start of the line
/// or just after `{`, `[` or `;`.  `None` for an argument position.
fn command_head_before_partial(
    source: &str,
    line: u32,
    character: u32,
    partial: &str,
) -> Option<String> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let word_start = col.checked_sub(partial.chars().count())?;
    if word_start == 0 || !chars[word_start - 1].is_whitespace() {
        return None;
    }
    let head_end = chars[..word_start]
        .iter()
        .rposition(|c| !c.is_whitespace())?
        + 1;
    let head_start = if chars[head_end - 1] == ']' {
        let mut depth = 0usize;
        let mut open = None;
        for i in (0..head_end).rev() {
            match chars[i] {
                ']' => depth += 1,
                '[' => {
                    depth -= 1;
                    if depth == 0 {
                        open = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        open?
    } else {
        chars[..head_end]
            .iter()
            .rposition(|c| c.is_whitespace() || matches!(c, '{' | '[' | ';'))
            .map_or(0, |i| i + 1)
    };
    let boundary = chars[..head_start]
        .iter()
        .rev()
        .find(|c| !c.is_whitespace());
    matches!(boundary, None | Some('{' | '[' | ';'))
        .then(|| chars[head_start..head_end].iter().collect())
}

/// The member bucket of the method body containing `offset` in `class_def`:
/// instance side (a method, constructor or destructor) or class side (a
/// `self method` / `classmethod`).  `None` outside every member body — `my`
/// is not callable there.
fn enclosing_member_bucket(
    class_def: &tcl_compiler::analyser::ClassDef,
    offset: u32,
) -> Option<crate::definition::MethodBucket> {
    use crate::definition::MethodBucket;
    let inside = |m: &tcl_compiler::analyser::MethodDef| {
        !m.body_span.is_empty() && m.body_span.start() <= offset && offset <= m.body_span.end()
    };
    if class_def
        .methods
        .values()
        .chain(class_def.constructors.iter())
        .chain(class_def.destructor.iter())
        .any(inside)
    {
        return Some(MethodBucket::Instance);
    }
    class_def
        .class_methods
        .values()
        .any(inside)
        .then_some(MethodBucket::Class)
}

/// Completion of the method name after the object's own dispatch — `my `,
/// `[self] `, `callback ` / `mymethod ` — inside a method body (#2602).
///
/// Offers the methods of the enclosing class's whole MRO (mixins included) and
/// the built-ins the registry says that reach can call.  `my` and the prefix
/// builders reach unexported members; `[self]` is the object's command, so it
/// offers exported ones only.  `None` outside a method body, or when nothing
/// prefix-matches, so completion falls through to the ordinary command list.
fn self_dispatch_completions(
    (source, line, character): (&str, u32, u32),
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let head = command_head_before_partial(source, line, character, partial)?;
    let reach = self_dispatch_reach(&head, registry, profile)?;
    let line_index = tcl_lexer::LineIndex::new(source);
    let offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    let owner = crate::definition::method_owner_at(analysis, source, offset);
    let own_state = owner.as_ref().and_then(|owner| {
        let at = line_index.position_at_utf16(owner.offset, source);
        crate::definition::object_member_state_at(
            analysis,
            source,
            owner.receiver,
            at.line,
            at.character.get(),
        )
    });
    let (class_q, bucket) = if let Some(class) = owner.and_then(|owner| owner.class) {
        class
    } else {
        let class_q = crate::definition::enclosing_class_at(analysis, offset)?;
        let class = analysis.all_classes.get(class_q)?;
        (class_q, enclosing_member_bucket(class, offset)?)
    };
    let all = method_items_reaching(
        analysis,
        Some(registry),
        (class_q, bucket),
        own_state,
        reach,
        profile,
    )?;
    let FilteredCandidates {
        candidates: items,
        fuzzy,
    } = filter_candidates(partial, all, |item| item.label.as_str());
    (!fuzzy && !items.is_empty()).then_some(items)
}

/// Complete the methods/subcommands callable on a receiver whose class
/// (`class_q`) is already resolved — a user-defined class walks the whole
/// MRO, a registry-modelled one reads its instance table (see
/// [`method_items`]).  Returns `None` when the class is unknown to both or
/// nothing prefix-matches, so the caller falls through to plain command
/// completion — a typo'd fragment is deliberately *not* fuzzy-matched
/// here, because the command/proc path this falls through to still offers
/// its own prefix matches; the response-level [`fuzzy_command_fallback`]
/// re-ranks these methods together with command candidates only once the
/// whole response would otherwise be empty.
fn method_completions(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    class_q: &str,
    bucket: crate::definition::MethodBucket,
    partial: &str,
    object_state: Option<&tcl_compiler::analyser::ObjectMemberState>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let all = method_items(
        analysis,
        Some(registry),
        class_q,
        bucket,
        object_state,
        profile,
    )?;
    let FilteredCandidates {
        candidates: items,
        fuzzy,
    } = filter_candidates(partial, all, |item| item.label.as_str());
    (!fuzzy && !items.is_empty()).then_some(items)
}

/// Every method item callable on `class_q` in the given `bucket`
/// (label-sorted) — gathered across the whole MRO so **inherited** methods
/// appear, not just the receiver class's own.  Overridden methods appear
/// once (the most-derived provider wins).  Only public methods are
/// offered (an external dispatch cannot reach private / unexported ones);
/// `destroy` is added as a universal instance method.  A class unknown to
/// the analysis falls through to the registry (`ObjectClassSpec` / a
/// self-referential Tk widget spec), which models no
/// class/instance distinction, so `bucket` is moot there.  The candidate
/// universe behind [`method_completions`] and [`fuzzy_command_fallback`].
///
/// Instance dispatch (`$obj method` / a bound `CLASS create NAME` command
/// — [`MethodBucket::Instance`]) reaches *instance* methods only.
/// Class-command dispatch (`CLASS method` —
/// [`MethodBucket::Class`]) reaches class-side methods only, and an
/// ancestor-provided `self method` (not `ooutil`'s `classmethod`, which
/// does propagate — see [`crate::definition::MethodBucket`]'s doc) only
/// from the exact class that declared it.  Each bucket excludes the
/// other's methods to avoid suggesting one that would error at the
/// receiver's dispatch site.
fn method_items(
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    class_q: &str,
    bucket: crate::definition::MethodBucket,
    object_state: Option<&tcl_compiler::analyser::ObjectMemberState>,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    method_items_reaching(
        analysis,
        registry,
        (class_q, bucket),
        object_state,
        tcl_registry::definer::MethodReach::ObjectCommand,
        profile,
    )
}

/// The methods an instance inherits from `base`, a class only the registry
/// knows, less those its own `oo::objdefine` unexported.
fn inherited_registry_items<'a>(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    base: &'a str,
    object_state: Option<&'a tcl_compiler::analyser::ObjectMemberState>,
    profile: &'static tcl_dialect::DialectProfile,
) -> impl Iterator<Item = CompletionItem> + use<'a> {
    registry_method_items(analysis, registry, base, profile)
        .unwrap_or_default()
        .into_iter()
        .filter(move |item| object_state.is_none_or(|st| !st.unexports.contains(&item.label)))
        .map(move |item| CompletionItem {
            detail: Some(format!("method — inherited from {base}")),
            ..item
        })
}

fn method_item(name: &str, detail: String) -> CompletionItem {
    CompletionItem {
        label: name.to_string(),
        insert_text: name.to_string(),
        kind: CompletionKind::Function,
        detail: Some(detail),
        ..CompletionItem::default()
    }
}

/// [`method_items`] for a dispatch that reaches the object by `reach`: an
/// [`ObjectCommand`](tcl_registry::definer::MethodReach::ObjectCommand) call
/// (`$obj m`, `[self] m`) sees exported members only, while
/// [`SelfDispatch`](tcl_registry::definer::MethodReach::SelfDispatch) (`my m`)
/// bypasses export filtering — an unexported member and an unexported
/// built-in (`variable`, `varname`, `eval`) are callable — though a `private`
/// member stays visible only in its own class (tclsh 9.0.4 / 8.6.18).
pub(crate) fn method_items_reaching(
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    (class_q, bucket): (&str, crate::definition::MethodBucket),
    object_state: Option<&tcl_compiler::analyser::ObjectMemberState>,
    reach: tcl_registry::definer::MethodReach,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    use crate::definition::MethodBucket;
    use tcl_registry::definer::MethodReach;
    if !analysis.all_classes.contains_key(class_q) {
        return registry_method_items(analysis, registry?, class_q, profile);
    }
    let mro = analysis
        .class_hierarchy()
        .mro_map
        .get(class_q)
        .cloned()
        .unwrap_or_else(|| vec![class_q.to_string()]);
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let mut items: Vec<CompletionItem> = Vec::new();
    // Per-object members first — `TclOO` layers an `oo::objdefine`d method
    // ahead of the class chain, so the receiver's own members claim their
    // names before any class provider.
    if bucket == MethodBucket::Instance
        && let Some(st) = object_state
    {
        layer_per_object_members(st, reach, &mut seen, &mut items);
    }
    for cls in &mro {
        let Some(cd) = analysis.all_classes.get(cls) else {
            // A base class only the registry knows.
            if bucket == MethodBucket::Instance
                && let Some(registry) = registry
            {
                items.extend(
                    inherited_registry_items(analysis, registry, cls, object_state, profile)
                        .filter(|item| seen.insert(item.label.clone())),
                );
            }
            continue;
        };
        let bucketed: Vec<(&String, &tcl_compiler::analyser::MethodDef)> = match bucket {
            MethodBucket::Instance => cd.methods.iter().collect(),
            MethodBucket::Class => cd
                .class_methods
                .iter()
                .filter(|(_, m)| cls.as_str() == class_q || !m.is_self_method)
                .collect(),
        };
        // Per-object visibility flips override the declared state for this
        // receiver: an `oo::objdefine … export` revives an unexported class
        // member, an `… unexport` masks an exported one.
        let flipped = |name: &str, declared_public: bool| {
            object_state.map_or(declared_public, |st| {
                if bucket != MethodBucket::Instance {
                    return declared_public;
                }
                if st.exports.contains(name) {
                    true
                } else if st.unexports.contains(name) {
                    false
                } else {
                    declared_public
                }
            })
        };
        let admitted = |name: &str, visibility: &str| match reach {
            MethodReach::ObjectCommand => flipped(name, visibility == "public"),
            MethodReach::SelfDispatch => {
                visibility != tcl_registry::definer::DeclaredMemberVisibility::Private.as_str()
                    || cls == class_q
            }
        };
        let mut methods: Vec<(&String, &str)> = bucketed
            .into_iter()
            .filter(|(n, m)| admitted(n, &m.visibility))
            .map(|(n, _)| (n, cls.as_str()))
            .collect();
        methods.sort_by(|a, b| a.0.cmp(b.0));
        for (name, provider) in methods {
            if !seen.insert(name.clone()) {
                continue;
            }
            let detail = if provider == class_q {
                format!("method — {class_q}")
            } else {
                format!("method — inherited from {provider}")
            };
            items.push(method_item(name, detail));
        }
    }
    // Methods the class system *generates* from declared `property` members
    // (`oo::configurable`'s `configure`) — written by no `method` body, so
    // the MRO walk above cannot see them.  The same registry-driven set the
    // W308 existence check and the semantic-token classifier consult:
    // completion offering a method those two accept is the
    // whole point of sharing the predicate.  Instance-only — the accessor
    // is an instance method on the configurable class, not a class-side one.
    if bucket == MethodBucket::Instance {
        for name in analysis
            .class_hierarchy()
            .property_accessor_methods(registry, class_q)
        {
            if seen.insert(name.to_string()) {
                let detail = "method — generated property accessor".to_string();
                items.push(method_item(name, detail));
            }
        }
    }
    if bucket == MethodBucket::Class
        && let Some(registry) = registry
    {
        push_manufacturer_methods(analysis, registry, class_q, &mut seen, &mut items);
    }
    if bucket == MethodBucket::Instance {
        push_builtin_object_methods(analysis, registry, class_q, reach, &mut seen, &mut items);
    }
    items.sort_by(|a, b| a.label.cmp(&b.label));
    Some(items)
}

/// The words that make an object of `class_q` (`new`, `create`), with the
/// arguments of its constructor.
fn push_manufacturer_methods(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    class_q: &str,
    seen: &mut FxHashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    let Some(grammar) = analysis.class_definer_grammar(registry, class_q) else {
        return;
    };
    let hierarchy = analysis.class_hierarchy();
    let constructor = hierarchy
        .mro_or_self(class_q)
        .iter()
        .find_map(|class| analysis.all_classes.get(class)?.constructors.last());
    let params = constructor
        .filter(|def| !def.params.is_empty())
        .map_or_else(String::new, |def| {
            format!(" {}", crate::hover::params_text(&def.params))
        });
    for method in grammar.manufacturers {
        if analysis
            .class_manufacturer_method(registry, class_q, method.keyword)
            .is_some()
            && seen.insert(method.keyword.to_owned())
        {
            let name = method.names_instance_at.map_or("", |_| " name");
            items.push(method_item(
                method.keyword,
                format!("{}{name}{params}", method.keyword),
            ));
        }
    }
}

/// The `-name` options of a generated property accessor (`$o configure -…`).
fn property_option_completions(
    source: &str,
    (line, character): (u32, u32),
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let index = tcl_lexer::LineIndex::new(source);
    let class = crate::oo_words::accessor_option_class(DefinitionPosition {
        source,
        line,
        character,
        offset: crate::definition::byte_offset_at(&index, source, line, character),
        analysis,
        registry,
        profile,
    })?;
    let hierarchy = analysis.class_hierarchy();
    let line_text = source.split('\n').nth(line as usize)?;
    let end = utf16_col_to_char_col(line_text, character);
    let typed: String = line_text.chars().take(end).collect();
    let typed = &typed[typed.rfind([' ', '\t']).map_or(0, |at| at + 1)..];
    let edit = CompletionEdit {
        new_text: String::new(),
        start_char: char_col_to_utf16(line_text, end - typed.chars().count()),
        end_char: character,
    };
    let mut seen = FxHashSet::default();
    let mut items = Vec::new();
    for ancestor in hierarchy.mro_or_self(class) {
        let Some(def) = analysis.all_classes.get(&ancestor) else {
            continue;
        };
        for property in def.properties.values() {
            let label = format!("-{}", property.name);
            if label.starts_with(typed) && seen.insert(label.clone()) {
                items.push(CompletionItem {
                    insert_text: label.clone(),
                    kind: CompletionKind::EnumValue,
                    detail: Some(format!("{} property — {ancestor}", property.kind)),
                    text_edit: Some(CompletionEdit {
                        new_text: label.clone(),
                        ..edit.clone()
                    }),
                    label,
                    ..CompletionItem::default()
                });
            }
        }
    }
    items.sort_by(|a, b| a.label.cmp(&b.label));
    (!items.is_empty()).then_some(items)
}

/// The methods every instance has without the class declaring them —
/// `destroy` through the object command; `variable`, `varname`, `eval`,
/// `unknown` and `<cloned>` as well through `my` — as the definer family's
/// registry row states them.  Instance side only: a class command's own
/// built-ins (`new`, `create`) are not offered here.
fn push_builtin_object_methods(
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    class_q: &str,
    reach: tcl_registry::definer::MethodReach,
    seen: &mut FxHashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    let Some(grammar) = registry
        .zip(analysis.all_classes.get(class_q))
        .and_then(|(registry, cd)| registry.get(&cd.metaclass))
        .and_then(|spec| spec.definition_body)
    else {
        return;
    };
    for builtin in grammar.builtin_object_methods {
        if builtin.receiver == tcl_registry::definer::BuiltinMethodReceiver::AnyObject
            && grammar.builtin_object_method(builtin.name, reach).is_some()
            && seen.insert(builtin.name.to_string())
        {
            items.push(CompletionItem {
                label: builtin.name.to_string(),
                insert_text: builtin.name.to_string(),
                kind: CompletionKind::Function,
                detail: Some("method — oo::object builtin".to_string()),
                documentation: Some(builtin.detail.to_string()),
                ..CompletionItem::default()
            });
        }
    }
}

/// The per-object leg of [`method_items`]: offer the
/// receiver's own externally dispatchable `oo::objdefine`d members ahead of
/// the class chain, and claim the names of its *unexported* per-object
/// members so they cannot resurface from the class walk — an unexported
/// per-object member masks the class-provided name for external dispatch
/// (`$o m` → `unknown method`, tclsh 9.0.4 / 8.6.14).  `my` reaches those too.
fn layer_per_object_members(
    st: &tcl_compiler::analyser::ObjectMemberState,
    reach: tcl_registry::definer::MethodReach,
    seen: &mut FxHashSet<String>,
    items: &mut Vec<CompletionItem>,
) {
    let mut per_object: Vec<&String> = st
        .methods
        .iter()
        .filter(|(_, m)| {
            m.visibility == "public" || reach == tcl_registry::definer::MethodReach::SelfDispatch
        })
        .map(|(n, _)| n)
        .collect();
    per_object.sort();
    for name in per_object {
        if !seen.insert(name.clone()) {
            continue;
        }
        items.push(CompletionItem {
            label: name.clone(),
            insert_text: name.clone(),
            kind: CompletionKind::Function,
            detail: Some("method — per-object (oo::objdefine)".to_string()),
            ..CompletionItem::default()
        });
    }
    seen.extend(
        st.methods
            .iter()
            .filter(|(_, m)| m.visibility != "public")
            .map(|(n, _)| n.clone()),
    );
}

/// Every instance method/subcommand item for a *registry*-modelled class:
/// a tcllib-style factory (`report::report`, `struct::graph` — a distinct
/// `ObjectClassSpec`) or a Tk/ttk widget (self-referential — `class_q`
/// names its own `CommandSpec`, whose `subcommands` *is* its instance
/// dispatch table).  Tries the dedicated object class first since that is
/// the precise, intended shape; the self-referential widget case falls
/// back to the class's own `CommandSpec` when it has no separate
/// `ObjectClassSpec` (matching [`CommandRegistry::instance_methods`]). The
/// registry also applies the owning package's lifecycle floor before returning
/// a row, so Tk 9.1-only methods cannot leak into an older resolved profile.
/// Fragment matching happens in [`method_completions`].
fn registry_method_items(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    class_q: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let package_version = registry.get(class_q).and_then(|spec| {
        crate::document_floor::DocumentFloor::new(analysis, profile).for_spec(spec)
    });
    let methods = registry.instance_methods_at(
        class_q,
        package_version,
        Some(crate::document_context_for_profile(profile).authoring_query()),
    );
    let mut items: Vec<CompletionItem> = methods
        .into_iter()
        .map(|m| CompletionItem {
            label: m.name.to_owned(),
            insert_text: m.name.to_owned(),
            kind: CompletionKind::Function,
            detail: Some(format!("method — {class_q}")),
            documentation: (!m.detail.is_empty()).then(|| m.detail.to_owned()),
            ..CompletionItem::default()
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    items.sort_by(|a, b| a.label.cmp(&b.label));
    Some(items)
}

/// Detect a `-switch` partial at the cursor.  Returns
/// `Some(switch_partial)` (including the leading dash) when
/// the character immediately preceding the identifier run
/// before the cursor is a `-`; returns `None` otherwise.
///
/// `partial` is the identifier-only partial computed by
/// [`word_partial_at_position`]; the helper reconstructs the
/// switch-aware partial by prepending the dash without
/// re-walking the line.
/// The guaranteed-available version floor for a command's owning package,
/// resolved from the document's `package require` statements.
///
/// The rule itself lives in [`crate::document_floor::DocumentFloor`], the one
/// place a request-time provider resolves a floor, so every consumer reads it
/// without copying it.
fn package_version_floor<'a>(
    analysis: &'a AnalysisResult,
    spec: &tcl_registry::CommandSpec,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<&'a str> {
    crate::document_floor::DocumentFloor::new(analysis, profile).for_spec(spec)
}

fn switch_partial_at_position(
    source: &str,
    line: u32,
    character: u32,
    partial: &str,
) -> Option<String> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());
    let start = col.checked_sub(partial.chars().count())?;
    if start == 0 {
        return None;
    }
    if chars[start - 1] != '-' {
        return None;
    }
    Some(format!("-{partial}"))
}

fn switch_completions(
    options: &[tcl_registry::hover::OptionSpec],
    profile: &'static tcl_dialect::DialectProfile,
    parent_surface: Option<&'static [SpecSurface]>,
    partial: &str,
    edit: (u32, u32),
    package_version: Option<&str>,
) -> Vec<CompletionItem> {
    let mut opts: Vec<_> = options
        .iter()
        .filter(|opt| {
            opt.available_for_version(package_version)
                && crate::document_context_for_profile(profile)
                    .option_available(opt, parent_surface)
        })
        .collect();
    opts.sort_unstable_by_key(|opt| opt.name);
    let FilteredCandidates {
        candidates: opts,
        fuzzy,
    } = filter_candidates(partial, opts, |opt| opt.name);
    let mut items: Vec<CompletionItem> = opts
        .into_iter()
        .map(|opt| {
            let doc = (!opt.detail.is_empty()).then(|| opt.detail.to_owned());
            CompletionItem {
                label: opt.name.to_owned(),
                insert_text: opt.name.to_owned(),
                kind: CompletionKind::Function,
                detail: doc.clone(),
                documentation: doc,
                sort_text: None,
                is_snippet: false,
                filter_text: None,
                text_edit: Some(CompletionEdit {
                    start_char: edit.0,
                    end_char: edit.1,
                    new_text: opt.name.to_owned(),
                }),
            }
        })
        .collect();
    if fuzzy {
        // `partial` carries the leading dash, matching the on-screen
        // fragment the replace edit covers.
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// Compute iRules event-name completions for `when EVENT { body }`.
/// Returns one [`CompletionItem`] per event registered in the
/// shared [`tcl_registry::events::EventRegistry`] whose name starts
/// with `partial` (case-sensitive — event names are all-uppercase
/// snake-case by convention).
///
/// The registry is built once per call.  `EventRegistry::build`
/// materialises a small static table at runtime; for completion
/// (one call per user keystroke at a `when ` site) that's
/// negligible.  Threading a cached registry through the public
/// `completions()` signature would force every caller to plumb it
/// even when iRules isn't in scope, so we keep it local instead.
fn event_name_completions(partial: &str) -> Vec<CompletionItem> {
    let reg = tcl_registry::events::EventRegistry::build();
    // Lifecycle rule: completion omits *retired* events and keeps
    // deprecated ones, labelled with their deprecating release. The target is
    // the axis default (the oldest-supported release) since this entry
    // point carries no resolved BIG-IP version.
    let target = tcl_dialect::VersionKey::BigipVersion.default_version();
    let mut names: Vec<&str> = reg
        .all_event_names()
        .into_iter()
        .filter(|name| {
            reg.event_lifecycle(name)
                .is_none_or(|life| life.available_at(target))
        })
        .collect();
    names.sort_unstable();
    let FilteredCandidates {
        candidates: names,
        fuzzy,
    } = filter_candidates(partial, names, |name| *name);
    let mut items: Vec<CompletionItem> = names
        .into_iter()
        .map(|name| {
            // Describe the event from its registry props (sides / transport /
            // implied profiles) so the item carries documentation.
            let doc = reg.get_props(name).map(|p| {
                let mut parts = vec![format!("F5 iRules event `{name}`")];
                if !p.implied_profiles.is_empty() {
                    parts.push(format!("Profiles: {}", p.implied_profiles.join(", ")));
                }
                if let Some(release) = p.lifecycle().deprecated {
                    parts.push(format!("Deprecated as of BIG-IP {release}"));
                }
                parts.join("\n\n")
            });
            CompletionItem {
                label: name.to_owned(),
                insert_text: name.to_owned(),
                kind: CompletionKind::Function,
                detail: Some("F5 iRules event".to_string()),
                sort_text: None,
                is_snippet: false,
                filter_text: None,
                text_edit: None,
                documentation: doc.or_else(|| Some(format!("F5 iRules event `{name}`"))),
            }
        })
        .collect();
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// Profiles eligible for first-argument completion from indexed substitution spans.
#[must_use]
pub fn supports_indexed_substitution_completion(profile: &tcl_dialect::DialectProfile) -> bool {
    profile.is_irules() || profile.is_fallback() || profile.is_tcl_release()
}

/// Complete the first argument in an indexed, source-exact substitution.
#[must_use]
pub fn event_substitution_completions(
    source: &str,
    offset: u32,
    sites: &[tcl_compiler::analyser::EventSubstitutionCommand],
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    let index = sites
        .partition_point(|site| site.head.start() < offset)
        .checked_sub(1)?;
    let site = &sites[index];
    if offset <= site.head.end() || offset > site.insertion_end {
        return None;
    }
    let partial = match site.first_argument {
        Some(argument) if offset > argument.end() => return None,
        Some(argument) => source.get(argument.start().min(offset) as usize..offset as usize)?,
        None => "",
    };
    let head = source.get(site.head.as_range())?;
    if may_be_rebound(head, analysis) {
        return None;
    }
    let spec = registry.get(head)?;
    if spec.subcommands.is_empty() {
        return None;
    }
    Some(subcommand_completions(spec, analysis, profile, partial))
}

/// Whether the document may give the global built-in ensemble `head` to another
/// command. Event handlers and bodies run after later declarations have
/// loaded, so the order in the source proves nothing.
fn may_be_rebound(head: &str, analysis: &AnalysisResult) -> bool {
    let qualified = tcl_compiler::naming::qualify("::", head);
    analysis.has_dynamic_providers
        || !analysis.command_aliases.is_empty()
        || !analysis.rename_offsets.is_empty()
        || !analysis.namespace_imports.is_empty()
        || !analysis.namespace_paths.is_empty()
        || !analysis.namespace_path_computed.is_empty()
        || !analysis.stub_commands.is_empty()
        || !analysis.ensemble_subcommand_targets.is_empty()
        || analysis.all_procs.contains_key(&qualified)
        || analysis.destroyed_commands.contains_key(&qualified)
}

/// Whether an iRule names a command that runs a script at run time. Such a
/// script can rebind a command for every event, even with `rename`, which the
/// rule compiler refuses in source.
fn writes_runtime_eval(source: &str, registry: &CommandRegistry) -> bool {
    source
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '{' | '}' | '"' | '[' | ']'))
        .filter_map(|word| registry.get(word))
        .any(|spec| {
            spec.traits
                .contains(tcl_registry::Traits::DYNAMIC_EVAL_BODY)
                && tcl_registry::irules_policy::irules_disabled_class(spec.name).is_none()
        })
}

/// Subcommands of the ensemble being typed anywhere a script is written, where
/// the first word of the line is another command's (#3540).
fn nested_subcommand_completions(
    source: &str,
    offset: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    partial: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<Vec<CompletionItem>> {
    // A cheap reading of the text first: most positions stop here.
    let (words, index) = crate::expr_context::command_words_at(source, offset as usize)?;
    let [head] = words.as_slice() else {
        return None;
    };
    let spec = registry.get(head)?;
    if index != 1 || spec.subcommands.is_empty() || may_be_rebound(head, analysis) {
        return None;
    }
    let at = crate::cursor_command::command_at(source, offset as usize, registry, profile)?;
    if at.head != *head || at.word != 1 {
        return None;
    }
    if profile.is_irules() && writes_runtime_eval(source, registry) {
        return None;
    }
    // The command, and each one whose body it is written in, must keep its
    // built-in meaning in every namespace: a body may run in any of them.
    let written = tcl_compiler::command_binding::written_rebindings(source, registry);
    let tail = tcl_compiler::naming::key_tail;
    let rebound = |name: &str| {
        written.names.contains(tail(name))
            || analysis
                .all_procs
                .keys()
                .any(|proc| tail(proc) == tail(name))
    };
    if written.unnamed || rebound(head) || at.owners.iter().any(|owner| rebound(owner)) {
        return None;
    }
    Some(subcommand_completions(spec, analysis, profile, partial))
}

fn subcommand_completions(
    spec: &tcl_registry::CommandSpec,
    analysis: &AnalysisResult,
    profile: &'static tcl_dialect::DialectProfile,
    partial: &str,
) -> Vec<CompletionItem> {
    // Only subcommands available under the active profile are offered —
    // the §5.1 `available_subcommands` gap: `dict getwithdefault` (9.0+)
    // must not be offered in an 8.6 buffer, and an iRules-only subcommand
    // must not surface in plain Tcl.
    let floor = package_version_floor(analysis, spec, profile);
    let mut subs: Vec<&tcl_registry::SubCommand> = crate::document_context_for_profile(profile)
        .available_subcommands(spec)
        .into_iter()
        .filter(|sub| sub.available_for_version(floor))
        .collect();
    subs.sort_unstable_by_key(|sub| sub.name);
    let FilteredCandidates {
        candidates: subs,
        fuzzy,
    } = filter_candidates(partial, subs, |sub| sub.name);
    let mut items: Vec<CompletionItem> = subs
        .into_iter()
        .map(|sub| CompletionItem {
            label: sub.name.to_owned(),
            insert_text: sub.name.to_owned(),
            kind: CompletionKind::Function,
            // Surface the registry's one-line description, exactly as the
            // sub-subcommand / scoped-op / arg-value completions already do
            // — `string <TAB>` shows what each operation does, not a bare
            // name list.
            detail: (!sub.detail.is_empty()).then(|| sub.detail.to_owned()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        })
        .collect();
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// The scoped command environment active at the cursor, if the position falls
/// inside a recorded scoped body (a `report::defstyle` style script).
fn scoped_env_at(
    analysis: &AnalysisResult,
    source: &str,
    line: u32,
    character: u32,
    line_index: &tcl_lexer::LineIndex,
) -> Option<&'static tcl_registry::scoped::ScopedCommandEnv> {
    let offset = crate::definition::byte_offset_at(line_index, source, line, character);
    analysis
        .scoped_command_regions
        .iter()
        .find(|r| r.contains(offset))
        .map(|r| r.env)
}

/// The definition-body grammar whose members are the **whole** answer at the
/// cursor's command position, or `None` when the position also admits
/// ordinary commands.
///
/// Registry data decides every part of it. Whether the document has closed
/// bodies at all is [`CommandRegistry::document_grammar`]: a dialect whose
/// *file* is itself a declaration body declares one, and nothing in such a
/// document is ever evaluated, so a block inside it admits its grammar's
/// members and nothing else. A document with no document grammar is a script,
/// and a definition body in a script is still executable Tcl — `oo::class
/// create C { if {…} { method m {} {…} } }` is legal and runs — so its bodies
/// stay open and completion there is unchanged. Below the root it is the same
/// nesting rule the folding and semantic-token walks apply
/// ([`crate::oo_body::definition_grammar_at`]). No dialect or declaration name
/// appears here.
fn definition_grammar_at_position(
    source: &str,
    line: u32,
    character: u32,
    line_index: &tcl_lexer::LineIndex,
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
) -> Option<&'static tcl_registry::definer::DefinitionBodyGrammar> {
    registry.document_grammar()?;
    let offset = crate::definition::byte_offset_at(line_index, source, line, character);
    crate::oo_body::definition_grammar_at(
        source,
        offset,
        registry,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        Some(profile.surface_query()),
    )
}

/// Completion items for the member words of a definition-body grammar — the
/// declarations legal at this position and nothing else.
///
/// A member's detail and documentation come from its own [`CommandSpec`] when
/// it has one (every `SslicTcl` and `SpecTcl` word does), so a grammar-driven
/// item is as informative as an ordinary command item; a member that is only a
/// grammar row still completes, with no detail.
fn grammar_member_completions(
    grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    partial: &str,
    registry: &CommandRegistry,
) -> Vec<CompletionItem> {
    grammar
        .members
        .iter()
        .filter(|member| partial.is_empty() || member.keyword.starts_with(partial))
        .map(|member| {
            let spec = registry.get(member.keyword);
            CompletionItem {
                label: member.keyword.to_owned(),
                insert_text: member.keyword.to_owned(),
                kind: CompletionKind::Function,
                detail: spec.map(|s| command_detail(s, registry)),
                sort_text: None,
                is_snippet: false,
                filter_text: None,
                text_edit: None,
                documentation: spec
                    .and_then(|s| s.hover.as_ref())
                    .map(|h| h.summary.to_owned()),
            }
        })
        .collect()
}

/// Offer the commands of `env` that `items` does not have yet.
fn add_scoped_commands(
    items: &mut Vec<CompletionItem>,
    env: Option<&'static tcl_registry::scoped::ScopedCommandEnv>,
    partial: &str,
) {
    let Some(env) = env else {
        return;
    };
    let present: FxHashSet<String> = items.iter().map(|i| i.label.clone()).collect();
    items.extend(
        scoped_command_completions(env, partial)
            .into_iter()
            .filter(|item| !present.contains(&item.label)),
    );
}

/// Completion items for the command heads of a scoped environment matching
/// `partial` (`top`, `data`, `columns`, … inside a `report::defstyle` body).
fn scoped_command_completions(
    env: &'static tcl_registry::scoped::ScopedCommandEnv,
    partial: &str,
) -> Vec<CompletionItem> {
    env.commands
        .iter()
        .filter(|c| partial.is_empty() || c.name.starts_with(partial))
        .map(|c| CompletionItem {
            label: c.name.to_owned(),
            insert_text: c.name.to_owned(),
            kind: CompletionKind::Function,
            detail: (!c.detail.is_empty()).then(|| c.detail.to_owned()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        })
        .collect()
}

/// Completion items for the ensemble operations of a scoped command
/// (`set` / `get` / `enable` / … after `top ` in a `report::defstyle` body).
fn scoped_op_completions(
    cmd: &'static tcl_registry::scoped::ScopedCommand,
    partial: &str,
) -> Vec<CompletionItem> {
    let ops: Vec<&tcl_registry::SubCommand> = cmd.subcommands.iter().collect();
    let FilteredCandidates {
        candidates: ops,
        fuzzy,
    } = filter_candidates(partial, ops, |op| op.name);
    let mut items: Vec<CompletionItem> = ops
        .into_iter()
        .map(|s| CompletionItem {
            label: s.name.to_owned(),
            insert_text: s.name.to_owned(),
            kind: CompletionKind::Function,
            detail: (!s.detail.is_empty()).then(|| s.detail.to_owned()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        })
        .collect();
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// Build completions for the second-level subcommands of a two-level ensemble
/// (`info object <op>` / `info class <op>`), filtered by `partial`.  Each
/// item's detail is the operation's one-line description.
fn sub_subcommand_completions(
    mut subs: Vec<&'static tcl_registry::SubSubCommand>,
    partial: &str,
) -> Vec<CompletionItem> {
    subs.sort_unstable_by_key(|s| s.name);
    let FilteredCandidates {
        candidates: subs,
        fuzzy,
    } = filter_candidates(partial, subs, |s| s.name);
    let mut items: Vec<CompletionItem> = subs
        .into_iter()
        .map(|s| CompletionItem {
            label: s.name.to_owned(),
            insert_text: s.name.to_owned(),
            kind: CompletionKind::Function,
            detail: (!s.detail.is_empty()).then(|| s.detail.to_owned()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        })
        .collect();
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// Return the `n`-th whitespace-delimited word on `line` of
/// `source` (0-based), if present.  Used to recover the
/// subcommand keyword (word index 1) for argument-value
/// completion.
fn nth_word_on_line(source: &str, line: u32, n: usize) -> Option<String> {
    source
        .split('\n')
        .nth(line as usize)?
        .split_whitespace()
        .nth(n)
        .map(str::to_owned)
}

/// Build completions for a value position the registry declares boolean
/// (`ArgRole::Boolean`), filtered by `partial`.
///
/// The vocabulary is `tcl_registry::abbrev::BOOLEAN_KEYWORDS` — the same list
/// `resolve_boolean` accepts, so completion, the formatter's canonical-boolean
/// rewrite, and the analyser cannot disagree about what a boolean word is.
fn boolean_value_completions(partial: &str) -> Vec<CompletionItem> {
    let candidates: Vec<&&str> = tcl_registry::abbrev::BOOLEAN_KEYWORDS.iter().collect();
    let FilteredCandidates { candidates, fuzzy } = filter_candidates(partial, candidates, |v| **v);
    let mut items: Vec<CompletionItem> = candidates
        .into_iter()
        .map(|value| CompletionItem {
            label: (*value).to_owned(),
            insert_text: (*value).to_owned(),
            kind: CompletionKind::EnumValue,
            detail: Some("boolean".to_owned()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        })
        .collect();
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

fn arg_value_completions_from(
    mut values: Vec<&tcl_registry::ArgValue>,
    partial: &str,
) -> Vec<CompletionItem> {
    // Pre-sort by value so the prefix path's output matches the
    // historical post-build label sort, while the fuzzy path keeps its
    // `(distance, name)` ranking.
    values.sort_unstable_by_key(|v| v.value);
    let FilteredCandidates {
        candidates: values,
        fuzzy,
    } = filter_candidates(partial, values, |v| v.value);
    let mut items: Vec<CompletionItem> = values
        .into_iter()
        .map(|v| CompletionItem {
            label: v.value.to_owned(),
            insert_text: v.value.to_owned(),
            kind: CompletionKind::EnumValue,
            detail: (!v.detail.is_empty()).then(|| v.detail.to_owned()),
            sort_text: None,
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        })
        .collect();
    if fuzzy {
        decorate_fuzzy_items(&mut items, partial);
    }
    items
}

/// Map a usage count to its sort bucket (lower is better).
fn usage_bucket(count: usize) -> u8 {
    match count {
        c if c >= 50 => 0,
        c if c >= 20 => 1,
        c if c >= 8 => 2,
        c if c >= 3 => 3,
        c if c >= 1 => 4,
        _ => 5,
    }
}

/// Build a `HashMap<command_name, usage_count>` from the
/// analyser's per-document `command_invocations`.  Used as a
/// best-effort, document-local proxy for workspace-wide usage
/// counts.
fn document_usage_counts(analysis: &AnalysisResult) -> FxHashMap<String, usize> {
    let mut counts: FxHashMap<String, usize> = FxHashMap::default();
    for inv in &analysis.command_invocations {
        *counts.entry(inv.name.clone()).or_insert(0) += 1;
        if let Some(q) = inv.resolved_qualified_name.as_deref()
            && q != inv.name
        {
            *counts.entry(q.to_owned()).or_insert(0) += 1;
        }
    }
    counts
}

/// What kind of `TclOO` frame the completion cursor sits in — which decides
/// whether the `oo::Helpers` family's bare spellings may be offered.
///
/// Thin position-to-offset wrapper over the crate's single frame
/// classifier, so completion, hover, and the analyser's W123 emitter all
/// answer from the same scope walk.
fn oo_frame_at(
    analysis: &AnalysisResult,
    source: &str,
    line: u32,
    character: u32,
    line_index: &tcl_lexer::LineIndex,
) -> crate::oo_dispatch::OoFrame {
    let offset = crate::definition::byte_offset_at(line_index, source, line, character);
    crate::oo_dispatch::OoFrame::at(analysis, offset)
}

fn builtin_sort_text(name: &str, usage: usize) -> String {
    // `B<usage>_<name>` — built-ins sort after user procs (`A…`)
    // but before any item with no `sort_text`.  The two-digit
    // bucket prevents lexicographic confusion between 1 and 10.
    let rank = usage_bucket(usage);
    format!("B{rank:02}_{name}")
}

fn builtin_completions(
    registry: &CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
    partial: &str,
    usage: &FxHashMap<String, usize>,
    tk_loaded: bool,
    analysis: &AnalysisResult,
    oo_frame: crate::oo_dispatch::OoFrame,
) -> Vec<CompletionItem> {
    // Availability-gate the command list through the dialect profile: a
    // command whose spec restricts itself to later dialects (`try` is Tcl
    // 8.6+, `lseq` is 9.0+, …) must not be offered in an earlier-dialect
    // buffer, a vendor profile's composed mask admits its embedded Tcl core
    // (8.5 `dict` under f5-iapps), and the subtractive iRules disable list
    // filters the banned commands (§9 of the dialect-profile model).
    // `load_dialect` only *adds* dialect command sets (iRules / Tk / …); it
    // never removes a version-gated core command, so `command_names()`
    // still lists `try` under `tcl8.4`/`tcl8.5` — filter here via the same
    // profile resolution the analyser's W123 uses. An unknown dialect
    // (custom / non-Tcl) resolves to the permissive fallback environment.
    let profile = dialect;
    let context = crate::document_context_for_profile(profile);
    let mut names: Vec<&str> = registry
        .command_names()
        .filter(|n| partial.is_empty() || n.starts_with(partial))
        .filter(|n| {
            !registry.get(n).is_some_and(|spec| {
                spec.traits
                    .contains(tcl_registry::prelude::Traits::OPERATOR_COMMAND)
            })
        })
        .filter(|n| context.resolve_spec(registry, n).is_some())
        // A declaration word of an authoring dialect exists as a spec so it
        // can hover, complete, and arity-check *inside the block that names
        // it* — never at an open command position. Which words those are is
        // registry data (`Traits::DEFINITION_BODY_MEMBER_ONLY`); the
        // grammar-driven path above is where they are offered.
        .filter(|n| {
            registry.get(n).is_none_or(|spec| {
                !spec
                    .traits
                    .contains(tcl_registry::prelude::Traits::DEFINITION_BODY_MEMBER_ONLY)
            })
        })
        // A command whose *bare* spelling only works inside a `TclOO`
        // method context (`link` / `my` / `next` / `nextto` / `self` /
        // `classvariable`) is offered only there: completing
        // `link` at the top level would insert a call real Tcl rejects with
        // `invalid command name`. Which commands those are is registry data
        // (`Traits::TCLOO_METHOD_CONTEXT` plus
        // `Traits::TCLOO_REQUIRES_METHOD_FRAME`), never a name list here.
        // The gate is *callability*, not mere resolution: in a Tcl 9 class
        // `initialise` body the family resolves but all of it except `my`
        // raises `… may only be called from inside a method`, so only `my`
        // is offered there. The separately-registered `oo::Helpers::link`
        // spelling is unscoped and stays offered everywhere.
        .filter(|n| oo_frame.admits(registry, n))
        // Tk commands (`required_package == "Tk"`) are only offered once Tk
        // is loaded — see the `tk_loaded` computation in `completions` — and
        // never inside a vendor shell: an F5 / EDA / bpf profile is a closed
        // world where a desktop library cannot be `package require`d, even if
        // the source says so. An environment can host Tk iff it declares a Tk
        // placement (redesign §3.2's placement claims); the EDA
        // shells are packaged vendors with no vendor_surface, so this keys off
        // the placement (eda-library-packages.md). The resolved context
        // answers hosting as one predicate
        // over the environment's own placements.
        .filter(|n| {
            (tk_loaded && context.can_host_package("Tk"))
                || registry
                    .get(n)
                    .is_none_or(|spec| spec.required_package != Some("Tk"))
        })
        // Package-version gate: a command introduced in a later package release
        // (`ttk::*` needs Tk 8.5) must not be offered when this file's
        // `package require <pkg> <req>` guarantees only an older version — the
        // same floor W135 checks.  A package required without a version, or not
        // required at all, yields no floor and stays permissive.
        .filter(|n| {
            registry.get(n).is_none_or(|spec| {
                let floor = package_version_floor(analysis, spec, profile);
                // On a keyed ambient axis (the F5 surfaces) the declared
                // range applies: explicit introduction or the 15.0
                // baseline, plus any removal release.
                match (context.keyed_version_range(spec), floor) {
                    (Some((min, max)), Some(floor)) => {
                        tcl_registry::version::within_range(floor, min, max)
                    }
                    _ => spec.available_for_version(floor),
                }
            })
        })
        .collect();
    names.sort_unstable();
    names
        .into_iter()
        .map(|name| {
            let count = usage.get(name).copied().unwrap_or(0);
            // The *profile-resolved* spec, not `registry.get`: a command
            // with more than one spec under one name (`link` is 9.0 core
            // plus an 8.6 Tcllib `ooutil` entry) would otherwise describe
            // itself with whichever duplicate came first — a Tcl 9 buffer
            // showed `tcllib (ooutil)` as the detail for a core command.
            // This is the same resolution the availability filter above
            // already applies, so the item and the decision to offer it
            // cannot disagree.
            let spec = context.resolve_spec(registry, name);
            CompletionItem {
                label: name.to_owned(),
                insert_text: name.to_owned(),
                kind: CompletionKind::Function,
                detail: spec.map(|s| command_detail(s, registry)),
                sort_text: Some(builtin_sort_text(name, count)),
                is_snippet: false,
                filter_text: None,
                text_edit: None,
                documentation: spec
                    .and_then(|s| s.hover.as_ref())
                    .map(|h| h.summary.to_owned()),
            }
        })
        .collect()
}

/// `expr` math-function completions — the bare names
/// (`sin`, `max`, …) that are callable *only* inside an expression.
///
/// Sourced from the registry's own `::tcl::mathfunc::*` specs
/// ([`CommandRegistry::math_function_names`] / `math_function_spec`), which
/// are themselves derived from `tcl_syntax::expr::mathfunc` — one canonical
/// table, no second list here — and gated on the profile's `expr`-grammar
/// version, so `max` never appears under `tcl8.4` and `gamma` only under
/// `tcl9.1`.
///
/// Ranked in the local-symbol tier (`A000_…`, alongside the most-used local
/// procs and ahead of the `B…` built-ins) because at this position they are
/// the candidates that can actually be called: an ordinary command is
/// reachable inside an expression only through a `[…]` substitution, which is
/// a different cursor context.
fn math_function_completions(
    registry: &CommandRegistry,
    profile: &'static tcl_dialect::DialectProfile,
    partial: &str,
) -> Vec<CompletionItem> {
    registry
        .math_function_names(profile)
        .into_iter()
        .filter(|name| partial.is_empty() || name.starts_with(partial))
        .map(|name| {
            let spec = registry.math_function_spec(name, profile);
            CompletionItem {
                label: name.to_owned(),
                insert_text: name.to_owned(),
                kind: CompletionKind::Function,
                detail: Some("expr math function".to_owned()),
                sort_text: Some(format!("A000_{name}")),
                is_snippet: false,
                filter_text: None,
                text_edit: None,
                documentation: spec
                    .and_then(|s| s.hover.as_ref())
                    .map(|h| h.summary.to_owned()),
            }
        })
        .collect()
}

/// Completion-detail provenance string for a built-in command:
/// `tcllib (PKG)` / `stdlib (PKG)` / `Tk` / `built-in`.  Tcllib takes
/// precedence over a plain `required_package`; a package the profile
/// ships ambiently (an F5 surface — §7.1 axis C) is part of the runtime
/// and reads `built-in`, not like a require-gated stdlib package.
fn command_detail(
    spec: &tcl_registry::CommandSpec,
    registry: &tcl_registry::registry::CommandRegistry,
) -> String {
    if let Some(pkg) = spec.tcllib_package {
        format!("tcllib ({pkg})")
    } else if let Some(pkg) = spec.required_package
        && !registry.is_ambient_package(pkg)
    {
        if pkg == "Tk" {
            "Tk".to_string()
        } else {
            format!("stdlib ({pkg})")
        }
    } else {
        "built-in".to_string()
    }
}

/// Render a parameter-list summary for a proc completion's
/// `detail` field.
/// Returns `"(no args)"` for paramless procs, otherwise a
/// space-separated list with `{name default}` for optional
/// params.
fn proc_signature_str(proc_def: &ProcDef) -> String {
    if proc_def.params.is_empty() {
        return "(no args)".to_string();
    }
    proc_def
        .params
        .iter()
        .map(|p| {
            if p.has_default {
                let default = p.default_value.as_deref().unwrap_or("");
                format!("{{{} {}}}", p.name, default)
            } else {
                p.name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn proc_sort_text(name: &str, usage: usize) -> String {
    // `A<tier><usage>_<name>` — `tier = 0` reserved for
    // single-document user procs; `tier = 1` differentiates
    // same-file procs from workspace ones.
    let rank = usage_bucket(usage);
    format!("A0{rank:02}_{name}")
}

fn proc_completions(
    analysis: &AnalysisResult,
    partial: &str,
    usage: &FxHashMap<String, usize>,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let mut names: Vec<(&str, &ProcDef)> = analysis
        .all_procs
        .iter()
        .filter_map(|(qname, proc_def)| {
            // Match either the simple name or the qualified
            // name — the user may have typed the leading `::`.
            if proc_def.name.starts_with(partial) || qname.starts_with(partial) {
                Some((qname.as_str(), proc_def))
            } else {
                None
            }
        })
        .collect();
    names.sort_unstable_by_key(|(qname, _)| *qname);
    for (qname, proc_def) in names {
        let count = usage
            .get(proc_def.name.as_str())
            .copied()
            .max(usage.get(qname).copied())
            .unwrap_or(0);
        items.push(CompletionItem {
            label: proc_def.name.clone(),
            insert_text: qname.to_owned(),
            kind: CompletionKind::Function,
            detail: Some(proc_signature_str(proc_def)),
            sort_text: Some(proc_sort_text(&proc_def.name, count)),
            is_snippet: false,
            filter_text: None,
            text_edit: None,
            documentation: None,
        });
    }
    items
}

/// Proc-name completions for an `INVOKES_USER_PROC` argument (iRules
/// `call PROC_NAME`), with the fuzzy fallback: this list is the whole
/// response for that cursor context, so when no proc prefix-matches a
/// two-plus-character fragment the closest proc names are offered
/// instead of an empty list.
fn invoked_proc_completions(analysis: &AnalysisResult, partial: &str) -> Vec<CompletionItem> {
    let usage = document_usage_counts(analysis);
    let items = proc_completions(analysis, partial, &usage);
    if !items.is_empty() || partial.is_empty() {
        return items;
    }
    let FilteredCandidates {
        candidates: mut fallback,
        fuzzy,
    } = filter_candidates(partial, proc_completions(analysis, "", &usage), |item| {
        item_match_name(item, partial)
    });
    if fuzzy {
        decorate_fuzzy_items(&mut fallback, partial);
    }
    fallback
}

/// Response-level fuzzy fallback for the command-position path: called
/// by [`completions`] only when procs, built-ins, scoped heads,
/// workspace procs, and snippets all produced nothing for the typed
/// fragment.  Re-enumerates the same candidate universe the prefix
/// path consults — `$obj` methods when the command head is a known
/// instance, then user procs, built-ins, and scoped command heads —
/// and offers the closest names via [`filter_candidates`].
fn fuzzy_command_fallback(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    dialect: &'static tcl_dialect::DialectProfile,
    line_index: &tcl_lexer::LineIndex,
) -> Vec<CompletionItem> {
    let partial = word_partial_at_position(source, line, character);
    if partial.chars().count() < MIN_FUZZY_FRAGMENT_CHARS {
        return Vec::new();
    }
    let usage = document_usage_counts(analysis);
    let mut universe: Vec<CompletionItem> = Vec::new();
    // Receiver-method context — the method universe the instance branch of
    // `context_aware_completions` declined to fuzzy-match (see
    // `method_completions`) joins the ranking here, resolved with the same
    // `$var`-vs-bareword gate that branch applies.
    if let Some(registry) = registry
        && let Some(cmd) = method_word_receiver(source, line, character, dialect, registry)
        && let Some((recv, is_dollar)) = dispatch_receiver_of(&cmd, dialect)
        && let Some((class_q, bucket)) = crate::definition::receiver_class_and_bucket_at(
            analysis,
            &recv,
            is_dollar,
            crate::definition::byte_offset_at(line_index, source, line, character),
        )
    {
        let object_state =
            crate::definition::object_member_state_at(analysis, source, &recv, line, character);
        if let Some(methods) = method_items(
            analysis,
            Some(registry),
            class_q,
            bucket,
            object_state,
            dialect,
        ) {
            universe.extend(methods);
        }
    }
    universe.extend(proc_completions(analysis, "", &usage));
    if let Some(registry) = registry {
        // Both halves are placement facts — the
        // environment ships Tk ambient (`wish`), or this document required
        // it. No `SpecSurface` bit and no environment *name* is consulted.
        let tk_loaded = crate::document_context_for_dialect(dialect.name).ambient_package("Tk")
            || analysis.package_requires.iter().any(|req| req.name == "Tk");
        let oo_frame = oo_frame_at(analysis, source, line, character, line_index);
        universe.extend(builtin_completions(
            registry, dialect, "", &usage, tk_loaded, analysis, oo_frame,
        ));
    }
    if let Some(env) = scoped_env_at(analysis, source, line, character, line_index) {
        let present: FxHashSet<String> = universe.iter().map(|i| i.label.clone()).collect();
        universe.extend(
            scoped_command_completions(env, "")
                .into_iter()
                .filter(|item| !present.contains(&item.label)),
        );
    }
    let FilteredCandidates {
        candidates: mut items,
        fuzzy,
    } = filter_candidates(&partial, universe, |item| item_match_name(item, &partial));
    if fuzzy {
        decorate_fuzzy_items(&mut items, &partial);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;
    use tcl_dialect::model::{Family, SurfaceLayer};

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    /// [`analyse`] under Tcl 9.0 — for sources using 9.0-only class
    /// machinery (`oo::configurable`, `property`), which the 8.6 analysis
    /// the rest of this module uses does not model.
    fn analyse9(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl9.0").clone()
    }

    /// Half-typed lines once made the word scan stand still at a `;`.
    #[test]
    fn completion_ends_at_every_position_of_a_half_typed_line() {
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let registry = CommandRegistry::build_default();
            let dialect =
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
            for source in [
                "if {$a} {puts 1} else{puts 2; puts 3} ",
                "x{;} ",
                "x{a;b} ",
                "regsub -all , $s \\; s ",
                "puts \"a;b\"{;}[c;d]\\; é{;é} \\",
                "set x [a{;} \u{a0};{b;}\u{2028}{;} \u{1f600}",
            ] {
                let analysis = analyse(source);
                let width = u32::try_from(source.encode_utf16().count()).expect("a short line");
                for character in 0..=width {
                    let _ = completions(
                        source,
                        0,
                        character,
                        &analysis,
                        Some(&registry),
                        None,
                        dialect,
                    );
                }
            }
            done.send(()).expect("the test waits");
        });
        finished
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("completion must end at every position");
    }

    #[test]
    fn array_element_completion_does_not_eat_trailing_text_when_unclosed() {
        // `$arr(k more stuff` with no `)` — accepting `$arr(key)` must replace
        // only up to the cursor, not to end-of-line, so ` more stuff` survives
        // (issue 181).
        let src = "set arr(key) 1\nset v $arr(k more stuff\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Line 1, cursor just after `k`: `set v $arr(k` → char col 12.
        let items = completions(
            src,
            1,
            12,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let key = items
            .iter()
            .find(|i| i.label == "$arr(key)")
            .expect("array-element completion offered");
        let edit = key.text_edit.as_ref().expect("has a replace edit");
        assert_eq!(
            edit.end_char, 12,
            "replace range must stop at the cursor, not run to EOL"
        );
    }

    #[test]
    fn array_element_completion_swallows_existing_close_paren() {
        // With a closing `)`, the replace range extends through it so the old
        // index is fully replaced.
        let src = "set arr(key) 1\nset v $arr(k)\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            1,
            12,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let key = items
            .iter()
            .find(|i| i.label == "$arr(key)")
            .expect("array-element completion offered");
        let edit = key.text_edit.as_ref().expect("has a replace edit");
        assert_eq!(edit.end_char, 13, "replace range must cover the `)`");
    }

    #[test]
    fn obj_method_completion_includes_inherited() {
        let src = "oo::class create Animal {\n    method eat {} {}\n}\noo::class create Dog {\n    superclass Animal\n    method bark {} {}\n}\nset d [Dog new]\n$d \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$d ` on line 8.
        let items = completions(
            src,
            8,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"bark"), "own method missing: {labels:?}");
        assert!(
            labels.contains(&"eat"),
            "inherited method missing: {labels:?}"
        );
        assert!(labels.contains(&"destroy"), "builtin missing: {labels:?}");
        // The inherited one is labelled as such.
        let eat = items.iter().find(|i| i.label == "eat").unwrap();
        assert!(
            eat.detail
                .as_deref()
                .unwrap_or("")
                .contains("inherited from ::Animal"),
            "{:?}",
            eat.detail
        );
    }

    #[test]
    fn malformed_braced_instance_head_does_not_offer_method_completion() {
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n${x ba\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            4,
            6,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(
            !items.iter().any(|item| item.label == "bark"),
            "malformed `${{x` must not dispatch through real `x`: {items:?}"
        );
        for (head, name) in [
            ("${x}", Some("x")),
            ("$x", Some("x")),
            ("$arr(idx)", Some("arr(idx)")),
            ("$arr($i)", None),
            ("$::a:::b", Some("::a:::b")),
            ("$foo:::", Some("foo:::")),
            ("${x", None),
        ] {
            assert_eq!(variable_receiver(head).as_deref(), name, "{head}");
        }
    }

    fn variable_receiver(head: &str) -> Option<String> {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        super::dispatch_receiver_of(head, profile)
            .filter(|(_, is_variable)| *is_variable)
            .map(|(name, _)| name)
    }

    #[test]
    fn obj_method_completion_includes_generated_property_accessors() {
        // W308 and the semantic-token
        // classifier accept the `configure` an `oo::configurable`
        // class generates for its `property` members — completion must
        // offer the same surface, or the editor colours a method it will
        // not complete.  `cget` is not generated (`configurable.n`) and
        // must not be offered.
        let src = "oo::configurable create Point {\n    property x\n    method shift {} {}\n}\nset p [Point new]\n$p \n";
        let analysis = analyse9(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$p ` on line 5.
        let items = completions(
            src,
            5,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"shift"), "declared method: {labels:?}");
        assert!(
            labels.contains(&"configure"),
            "generated accessor missing: {labels:?}"
        );
        assert!(
            !labels.contains(&"cget"),
            "cget is not generated and must not be offered: {labels:?}"
        );
        let configure = items.iter().find(|i| i.label == "configure").unwrap();
        assert!(
            configure
                .detail
                .as_deref()
                .unwrap_or("")
                .contains("generated"),
            "{:?}",
            configure.detail
        );
    }

    #[test]
    fn obj_method_completion_inherits_generated_accessors_through_plain_subclass() {
        // A plain `oo::class` subclass of a configurable class inherits the
        // generated `configure` as a real method — same MRO fold as W308.
        let src = "oo::configurable create Point {\n    property x\n}\noo::class create Point3 {\n    superclass Point\n    property z\n}\nset p [Point3 new]\n$p \n";
        let analysis = analyse9(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$p ` on line 8.
        let items = completions(
            src,
            8,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"configure"),
            "inherited generated accessor missing: {labels:?}"
        );
    }

    #[test]
    fn obj_method_completion_offers_no_accessor_on_a_plain_class() {
        // The other direction: a plain `oo::class` with no configurable
        // ancestor has no `configure` — offering one would complete a
        // method that fails at dispatch (the W308 true positive's twin).
        let src = "oo::class create Plain {\n    method only {} {}\n}\nset p [Plain new]\n$p \n";
        let analysis = analyse9(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$p ` on line 4.
        let items = completions(
            src,
            4,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels.contains(&"configure"),
            "plain class must not offer configure: {labels:?}"
        );
    }

    #[test]
    fn obj_method_completion_includes_a_literal_foreach_installed_method() {
        // The loop-installed names must be offered exactly
        // like an ordinary written method — completion, like hover /
        // definition / outline, reads the same `ClassDef::methods` table.
        let src = concat!(
            "oo::class create Widget {\n",
            "    foreach m {alpha beta gamma} {\n",
            "        method $m {args} { return $args }\n",
            "    }\n",
            "    method fetch {item} { return $item }\n",
            "}\n",
            "set d [Widget new]\n",
            "$d \n",
        );
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$d ` on line 7.
        let items = completions(
            src,
            7,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        for name in ["alpha", "beta", "gamma", "fetch"] {
            assert!(labels.contains(&name), "{name} missing: {labels:?}");
        }
    }

    #[test]
    fn obj_method_completion_excludes_class_side_methods() {
        // `classmethod build` is callable on the *class* command, not on an
        // instance.  `$obj ` completion must offer the instance method
        // (`bark`) but not the class-side `build`.
        let src = "oo::class create Dog {\n    method bark {} {}\n    classmethod build {} {}\n}\nset d [Dog new]\n$d \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$d ` on line 5.
        let items = completions(
            src,
            5,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"bark"),
            "instance method missing: {labels:?}"
        );
        assert!(
            !labels.contains(&"build"),
            "class-side method must not appear on an instance: {labels:?}",
        );
    }

    #[test]
    fn obj_method_completion_survives_a_self_scoped_unexport_of_the_same_name() {
        // The visibility flip is sided: a class-object-side `unexport bark`
        // must not un-export the instance method of the same name, or
        // instance completion (which keeps only `visibility == "public"`)
        // drops `bark` entirely.
        // Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
        //   oo::class create C { method m {} {return inst-m}
        //                        self { method m {} {return class-m}
        //                               unexport m } }
        //   info class methods ::C  -> m        (instance side still exported)
        //   [::C new] m             -> inst-m   (still dispatches)
        let src = "oo::class create Dog {\n    method bark {} {}\n    self {\n        method bark {} {}\n        unexport bark\n    }\n}\nset d [Dog new]\n$d \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$d ` on line 8.
        let items = completions(
            src,
            8,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"bark"),
            "a `self`-scoped unexport must not hide the instance method: {labels:?}",
        );
    }

    #[test]
    fn class_command_completion_honours_a_self_scoped_unexport() {
        // The class-side half. Ignoring a `self`-scoped `unexport` leaves the
        // class command offering a member `::Counter m` rejects at runtime;
        // routing the flip to the class-object side makes it honour it.
        let hidden = "oo::class create Counter {\n    self {\n        method m {} {}\n        unexport m\n    }\n}\nCounter \n";
        let shown =
            "oo::class create Counter {\n    self {\n        method m {} {}\n    }\n}\nCounter \n";
        let registry = CommandRegistry::build_default();
        for (src, line, want) in [(hidden, 6, false), (shown, 5, true)] {
            let analysis = analyse(src);
            let items = completions(
                src,
                line,
                8,
                &analysis,
                Some(&registry),
                None,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            let offered = items
                .iter()
                .any(|i| i.label == "m" && i.detail.as_deref().unwrap_or("").contains("::Counter"));
            assert_eq!(offered, want, "{src}");
        }
    }

    #[test]
    fn class_command_completion_ignores_an_unwrapped_unexport() {
        // The mirror direction, and the false positive an un-sided setter
        // causes: an *unwrapped* `unexport` acts on the
        // instance side, so a class-object-side member of that name keeps its
        // exported state. Oracle: `oo::class create E2 { self { method
        // onlyclass {} {…} } }; oo::define E2 { unexport onlyclass }` leaves
        // `info object methods ::E2` -> onlyclass and `::E2 onlyclass` -> oc.
        let src = "oo::class create Counter {\n    self {\n        method onlyclass {} {}\n    }\n}\noo::define Counter {\n    unexport onlyclass\n}\nCounter \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            8,
            8,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        assert!(
            items.iter().any(|i| i.label == "onlyclass"),
            "an instance-side unexport must not hide a class-side method: {:?}",
            items.iter().map(|i| &i.label).collect::<Vec<_>>(),
        );
    }

    #[test]
    fn obj_method_completion_layers_per_object_members_and_flips() {
        // Per-object member state reaches completion: a
        // `oo::objdefine`d method is offered ahead of the class chain, a
        // per-object `unexport` masks a class-provided member (oracle:
        // `$d bark` → `unknown method "bark"`, tclsh 9.0.4 / 8.6.14), and a
        // per-object `export` revives one the name rule left unexported.
        let src = "oo::class create Dog {\n    method bark {} {}\n    method Fetch {} {}\n}\n\
                   set d [Dog new]\n\
                   oo::objdefine $d {\n    method roll {} {}\n    unexport bark\n    export Fetch\n}\n\
                   $d \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `$d ` on line 10.
        let items = completions(
            src,
            10,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"roll"),
            "the per-object member must be offered: {labels:?}",
        );
        assert!(
            !labels.contains(&"bark"),
            "a per-object unexport masks the class member: {labels:?}",
        );
        assert!(
            labels.contains(&"Fetch"),
            "a per-object export revives an unexported class member: {labels:?}",
        );
        let roll = items.iter().find(|i| i.label == "roll").unwrap();
        assert!(
            roll.detail.as_deref().unwrap_or("").contains("per-object"),
            "{:?}",
            roll.detail
        );
    }

    #[test]
    fn obj_method_completion_leaves_sibling_objects_untouched() {
        // TN (CRITICAL FP guard) for the per-object layering: another instance of
        // the same class carries none of the first object's per-object state.
        let src = "oo::class create Dog {\n    method bark {} {}\n}\n\
                   set d [Dog new]\n\
                   set e [Dog new]\n\
                   oo::objdefine $d {\n    method roll {} {}\n    unexport bark\n}\n\
                   $e \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            9,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"bark"),
            "the sibling's class member survives: {labels:?}",
        );
        assert!(
            !labels.contains(&"roll"),
            "another object's per-object member must not be offered: {labels:?}",
        );
    }

    #[test]
    fn obj_method_completion_omits_an_unwrapped_deleted_method() {
        // The same provider, destructive half. An unwrapped
        // `deletemethod` removes the instance method in real Tcl, so offering
        // it would complete a name the interpreter does not have.
        let src = "oo::class create Dog {\n    method bark {} {}\n    method sit {} {}\n    deletemethod bark\n}\nset d [Dog new]\n$d \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            6,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"sit"), "sibling missing: {labels:?}");
        assert!(
            !labels.contains(&"bark"),
            "deleted method must not be offered: {labels:?}",
        );
    }

    #[test]
    fn obj_method_completion_filters_by_partial() {
        let src = "oo::class create Dog {\n    method bark {} {}\n    method beg {} {}\n    method sit {} {}\n}\nset d [Dog new]\n$d b\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            6,
            4,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"bark") && labels.contains(&"beg"),
            "{labels:?}"
        );
        assert!(
            !labels.contains(&"sit"),
            "partial `b` should exclude sit: {labels:?}"
        );
    }

    /// A Tk widget's bareword instance path completes its own subcommands
    /// (a self-referential registry `object_class`, not a user class), same
    /// as `$var`-receiver completion above.
    #[test]
    fn widget_bareword_completion_offers_subcommands() {
        let src = "ttk::treeview .t\n.t i\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        // Cursor after `.t i` on line 1.
        let items = completions(
            src,
            1,
            4,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"instate")
                && labels.contains(&"identify")
                && labels.contains(&"insert"),
            "{labels:?}"
        );
        assert!(
            !labels.contains(&"curselection"),
            "must not offer an unrelated widget's subcommand: {labels:?}"
        );
    }

    #[test]
    fn widget_method_completion_follows_the_document_tk_floor() {
        fn labels(source: &str, dialect: &'static str, line: u32) -> Vec<String> {
            let analysis = analyse(source);
            let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
            completions(
                source,
                line,
                5,
                &analysis,
                Some(registry),
                None,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
            .into_iter()
            .map(|item| item.label)
            .collect()
        }

        let plain = "ttk::treeview .t\n.t c\n";
        assert!(
            !labels(plain, "tcl9.0", 1)
                .iter()
                .any(|name| name == "current")
        );
        assert!(
            labels(plain, "tcl9.1", 1)
                .iter()
                .any(|name| name == "current")
        );

        let raised = "package require Tk 9.1\nttk::treeview .t\n.t c\n";
        assert!(
            labels(raised, "tcl9.0", 2)
                .iter()
                .any(|name| name == "current"),
            "an unconditional package require must raise the completion floor"
        );
    }

    /// The `set lb [listbox .l]` return-value-capture shape completes too.
    #[test]
    fn widget_var_captured_completion_offers_subcommands() {
        let src = "set lb [listbox .l]\n$lb cu\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            1,
            6,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"curselection"), "{labels:?}");
    }

    /// A bareword that merely shares a name with an unrelated tracked
    /// variable must not offer method completion — only a name genuinely
    /// bound by a create call qualifies (mirrors
    /// `receiver_instance_class_gates_bare_on_created_commands` in
    /// definition.rs).
    #[test]
    fn bareword_completion_does_not_leak_unrelated_variable_class() {
        let src = "oo::class create Bar {\n    method get {} {}\n}\nset b [Bar new]\nb \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            4,
            2,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels.contains(&"get"),
            "bareword `b` was never created — must not complete as `Bar`: {labels:?}"
        );
    }

    #[test]
    fn dollar_trigger_at_eol_returns_partial() {
        let (trigger, partial) = variable_trigger("set x $", 0, 7, LexerConfig::default()).unwrap();
        assert_eq!(trigger, '$');
        assert_eq!(partial, "");
    }

    #[test]
    fn dollar_trigger_with_partial_name() {
        let (trigger, partial) =
            variable_trigger("set y $foo", 0, 10, LexerConfig::default()).unwrap();
        assert_eq!(trigger, '$');
        assert_eq!(partial, "foo");
    }

    #[test]
    fn brace_trigger_recognised() {
        let (trigger, partial) =
            variable_trigger("set y ${ba", 0, 10, LexerConfig::default()).unwrap();
        assert_eq!(trigger, '{');
        assert_eq!(partial, "ba");
    }

    #[test]
    fn space_resets_trigger_context() {
        // The `$` is followed by a space + new identifier — no
        // variable trigger active at the cursor.
        assert!(variable_trigger("set $ ab", 0, 8, LexerConfig::default()).is_none());
    }

    /// A lone `:` ends a name and a `::` run continues it (tclsh
    /// 8.4.20–9.1.0: `$a:b` reads `a`, `$a::` reads `a::`), and an array
    /// index runs to its `)` across spaces (`$arr(x y)` reads element `x y`).
    #[test]
    fn variable_trigger_reads_the_reference_the_lexer_reads() {
        let config = LexerConfig::default();
        assert!(variable_trigger("puts $a:", 0, 8, config).is_none());
        assert_eq!(
            variable_trigger("puts $a::", 0, 9, config),
            Some(('$', "a::".to_owned()))
        );
        assert_eq!(
            variable_trigger("puts $arr(x y", 0, 13, config),
            Some(('$', "arr(x y".to_owned()))
        );
        assert!(variable_trigger("puts $arr(x)", 0, 12, config).is_none());
    }

    /// `${a{b}` is closed under 8.x (name `a{b`) but still open under 9.x,
    /// which nests braces (tclsh 8.4.20–8.6 vs 9.0–9.1.0).
    #[test]
    fn braced_trigger_follows_the_release() {
        let config_for = |name: &str| {
            LexerConfig::from_grammar(
                tcl_dialect::DialectProfile::find(name)
                    .expect("catalogued release")
                    .grammar,
            )
        };
        assert!(variable_trigger("puts ${a{b}", 0, 11, config_for("tcl8.6")).is_none());
        assert_eq!(
            variable_trigger("puts ${a{b}", 0, 11, config_for("tcl9.0")),
            Some(('{', "a{b}".to_owned()))
        );
    }

    /// `$a:b` reads `a` and then text (tclsh 8.4.20–9.1.0), so it is not a
    /// single-reference instance head.
    #[test]
    fn instance_head_with_a_lone_colon_is_not_a_reference() {
        assert_eq!(variable_receiver("$a:b"), None);
    }

    #[test]
    fn variable_completion_lists_globals_alphabetically() {
        let src = "set apple 1\nset banana 2\nset $\n";
        let analysis = analyse(src);
        // Cursor after `$` on the third line.
        let items = completions(
            src,
            2,
            5,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(!items.is_empty(), "expected variable completions");
        assert_eq!(items[0].kind, CompletionKind::Variable);
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        // Alphabetical order.
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        assert_eq!(labels, sorted);
        assert!(labels.contains(&"$apple"));
        assert!(labels.contains(&"$banana"));
    }

    #[test]
    fn variable_completion_filters_by_partial() {
        let src = "set apple 1\nset banana 2\nset $b\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            2,
            6,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["$banana"]);
    }

    #[test]
    fn proc_completion_lists_user_defined_procs() {
        let src = "proc greet {} {}\nproc shout {} {}\ng\n";
        let analysis = analyse(src);
        // Cursor right after `g` on third line.
        let items = completions(
            src,
            2,
            1,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].kind, CompletionKind::Function);
        assert_eq!(items[0].label, "greet");
    }

    // usage-bucket sort-text

    #[test]
    fn usage_bucket_thresholds() {
        // Exhaustive bucket-table check across every threshold.
        assert_eq!(usage_bucket(0), 5);
        assert_eq!(usage_bucket(1), 4);
        assert_eq!(usage_bucket(2), 4);
        assert_eq!(usage_bucket(3), 3);
        assert_eq!(usage_bucket(7), 3);
        assert_eq!(usage_bucket(8), 2);
        assert_eq!(usage_bucket(19), 2);
        assert_eq!(usage_bucket(20), 1);
        assert_eq!(usage_bucket(49), 1);
        assert_eq!(usage_bucket(50), 0);
        assert_eq!(usage_bucket(1000), 0);
    }

    #[test]
    fn proc_sort_text_has_lower_bucket_for_used_procs() {
        // Three calls to `greet` and zero calls to `shout`.
        // The completion-list partial is empty (cursor on
        // line 6 col 0), so both procs surface — `greet` in
        // bucket 3 (≥3 calls) and `shout` in bucket 5 (no
        // calls).
        let src = "proc greet {} {}\nproc shout {} {}\ngreet\ngreet\ngreet\n\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            5,
            0,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let greet = items
            .iter()
            .find(|i| i.label == "greet")
            .unwrap_or_else(|| panic!("greet missing from {items:?}"));
        let greet_sort = greet.sort_text.as_deref().unwrap_or("");
        assert!(
            greet_sort.starts_with("A003_"),
            "greet sort_text {greet_sort:?} should land in bucket 3",
        );
        let shout = items
            .iter()
            .find(|i| i.label == "shout")
            .unwrap_or_else(|| panic!("shout missing from {items:?}"));
        let shout_sort = shout.sort_text.as_deref().unwrap_or("");
        assert!(
            shout_sort.starts_with("A005_"),
            "shout sort_text {shout_sort:?} should land in bucket 5",
        );
        // Lower bucket sorts first.
        assert!(greet_sort < shout_sort);
    }

    #[test]
    fn empty_partial_lists_all_procs() {
        let src = "proc alpha {} {}\nproc beta {} {}\n\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            2,
            0,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"alpha"));
        assert!(labels.contains(&"beta"));
    }

    // built-in command completion
    //
    // Tests pin the contract that a non-`None` registry parameter
    // extends proc-name completion with every command the
    // registry knows about, filtered by the partial typed at the
    // cursor.

    #[test]
    fn builtin_completion_lists_registry_commands_at_command_position() {
        // No user-defined procs, partial `pu` → `puts` (and any
        // other registered command beginning with `pu`) should
        // surface.
        let src = "pu\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            2,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"puts"),
            "expected `puts` from registry; got {labels:?}",
        );
    }

    #[test]
    fn builtin_completion_detail_shows_provenance() {
        // A core built-in shows `built-in`; a stdlib command shows its
        // `stdlib (PKG)` provenance from the registry `required_package`.
        let src = "pu\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            2,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let puts = items.iter().find(|i| i.label == "puts").expect("puts");
        assert_eq!(puts.detail.as_deref(), Some("built-in"), "{puts:?}");

        // `http::geturl` is a stdlib command requiring the `http` package.
        let src = "http::ge\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            0,
            8,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        if let Some(geturl) = items.iter().find(|i| i.label == "http::geturl") {
            assert_eq!(
                geturl.detail.as_deref(),
                Some("stdlib (http)"),
                "{geturl:?}"
            );
        }
    }

    #[test]
    fn command_detail_formats_each_provenance() {
        let reg = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        // built-in: no package.
        assert_eq!(command_detail(reg.get("puts").unwrap(), reg), "built-in");
        // stdlib: required_package set.
        if let Some(spec) = reg.get("http::geturl") {
            assert_eq!(command_detail(spec, reg), "stdlib (http)");
        }
        // An ambient vendor surface reads as part of the runtime, never as
        // a require-gated stdlib package (§7.1 axis C). The registry is what
        // is asked, so a pack's `ambient_package` row would read the same way.
        let ireg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let http2 = ireg.get("HTTP2::header").expect("HTTP2::header spec");
        assert_eq!(command_detail(http2, ireg), "built-in");
    }

    #[test]
    fn irules_subcommand_completion_uses_configured_bigip_version() {
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let profile = tcl_dialect::DialectProfile::irules();
        let c3d = registry.get("SSL::c3d").expect("SSL::c3d spec");

        let mut analysis = AnalysisResult::default();
        analysis.library_versions.bigip_version = Some("21.0.0".to_owned());
        let labels_21_0: Vec<String> = subcommand_completions(c3d, &analysis, profile, "")
            .into_iter()
            .map(|item| item.label)
            .collect();
        assert!(!labels_21_0.iter().any(|label| label == "cert_lifespan"));
        assert!(!labels_21_0.iter().any(|label| label == "cert_start_date"));

        analysis.library_versions.bigip_version = Some("21.1.0".to_owned());
        let labels_21_1: Vec<String> = subcommand_completions(c3d, &analysis, profile, "")
            .into_iter()
            .map(|item| item.label)
            .collect();
        assert!(labels_21_1.iter().any(|label| label == "cert_lifespan"));
        assert!(labels_21_1.iter().any(|label| label == "cert_start_date"));
    }

    #[test]
    fn builtin_completion_filters_by_partial() {
        // Partial `whi` should yield `while` but not unrelated
        // commands like `puts`.
        let src = "whi\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"while"),
            "expected `while`; got {labels:?}"
        );
        assert!(
            !labels.contains(&"puts"),
            "should NOT contain `puts` for partial `whi`; got {labels:?}",
        );
    }

    #[test]
    fn builtin_completion_skips_math_operators() {
        // The registry registers `+` / `-` / `*` / etc. as
        // commands (Tcl 9 `tcl::mathop`), but they don't make
        // sense as completion items at a command position.
        let src = "+\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            1,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        for op in &["+", "-", "*", "/", ">", ">=", "<", "<=", "==", "!="] {
            assert!(
                !labels.contains(op),
                "math operator `{op}` should be filtered out; got {labels:?}",
            );
        }
    }

    /// `SKIP_BUILTIN_NAMES` must cover the word-form mathop commands
    /// (`eq`/`ne`/`in`/`ni`, and the 9.0+ `lt`/`le`/`gt`/`ge`) as well as the
    /// 10 symbolic operators; otherwise they leak through as a nonsensical
    /// "did you mean `eq`?" at a command position.
    #[test]
    fn builtin_completion_skips_word_form_operators() {
        let src = "\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            0,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        for op in &["eq", "ne", "in", "ni", "lt", "le", "gt", "ge"] {
            assert!(
                !labels.contains(op),
                "word-form operator `{op}` should be filtered out; got {labels:?}",
            );
        }
    }

    #[test]
    fn builtin_completion_none_registry_keeps_minimal_behaviour() {
        // Passing `None` for the registry must not regress the
        // minimal port's behaviour — proc-name completion alone.
        let src = "proc helper {} {}\nhe\n";
        let analysis = analyse(src);
        let items_no_registry = completions(
            src,
            1,
            2,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels_no_registry: Vec<&str> =
            items_no_registry.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels_no_registry.contains(&"helper"),
            "expected `helper` proc; got {labels_no_registry:?}",
        );
        // No registry commands surface without the registry.
        assert_eq!(items_no_registry.len(), 1, "{items_no_registry:?}");
    }

    #[test]
    fn builtin_completion_merges_procs_and_registry() {
        // Both a user-defined proc and built-in commands should
        // surface when both apply.
        let src = "proc parade {} {}\npar\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            1,
            3,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"parade"),
            "expected user proc `parade`; got {labels:?}",
        );
        // `parray` is a stdlib command starting with `par`.
        assert!(
            labels.contains(&"parray"),
            "expected built-in `parray`; got {labels:?}",
        );
    }

    #[test]
    fn builtin_completion_skipped_inside_variable_trigger() {
        // Variable trigger (`$par`) must take precedence and
        // suppress built-in command completions even when a
        // registry is supplied, via the `variable_completions`
        // short-circuit at the top of `completions`.
        let src = "set apple 1\nset $par\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            1,
            8,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        // Only variable completions allowed here.
        for it in &items {
            assert_eq!(
                it.kind,
                CompletionKind::Variable,
                "variable trigger should suppress built-ins; got {it:?}",
            );
        }
    }

    // subcommand completion
    //
    // When the cursor sits at word-index 1 of a known command
    // whose spec declares non-empty `subcommands`, the
    // completion surface lists subcommand names (not user procs
    // or unrelated built-ins).

    #[test]
    fn subcommand_completion_surfaces_subcommands_at_word_index_1() {
        // `string l` — partial `l`, cursor at word-index 1 of
        // `string`.  The registry declares many `string`
        // subcommands; expect `length` and similar `l*` ones.
        let src = "string l\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            8,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"length"),
            "expected `length` subcommand; got {labels:?}",
        );
        // No proc / unrelated commands should leak through.
        assert!(
            !labels.contains(&"puts"),
            "subcommand context should not include `puts`; got {labels:?}",
        );
    }

    #[test]
    fn sub_subcommand_completion_surfaces_at_word_index_2() {
        // After `info object ` (word-index 2), offer the
        // OBJECT INTROSPECTION operations with their descriptions.
        let src = "info object \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            12,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"class"),
            "expected `class`; got {labels:?}"
        );
        assert!(
            labels.contains(&"methods"),
            "expected `methods`; got {labels:?}"
        );
        // Descriptions are surfaced as detail.
        assert!(
            items
                .iter()
                .find(|i| i.label == "class")
                .and_then(|i| i.detail.as_deref())
                .is_some_and(|d| !d.is_empty()),
            "expected a detail on the `class` op",
        );
        // Partial filters: `info class super` → `superclasses`.
        let src = "info class super\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            0,
            16,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["superclasses"],
            "prefix should filter; got {labels:?}"
        );
    }

    #[test]
    fn subcommand_completion_lists_all_subcommands_with_empty_partial() {
        // `string ` (cursor just past the space) — empty partial,
        // word-index 1 of `string`.  Should list every `string`
        // subcommand, alphabetically.
        let src = "string \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            7,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        // `string` has at minimum `length`, `match`, `range`,
        // `tolower`, `toupper` across all dialects.
        assert!(labels.contains(&"length"), "{labels:?}");
        assert!(labels.contains(&"match"), "{labels:?}");
        // Should be sorted.
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        assert_eq!(labels, sorted, "expected sorted subcommands");
    }

    #[test]
    fn subcommand_completion_falls_through_when_word_index_not_1() {
        // `string length f` — cursor at word-index 2 (after
        // `length` argument).  Subcommand completion should NOT
        // fire; we fall through to command + proc completion
        // (which would surface built-ins like `foreach`,
        // `format`, etc.).
        let src = "string length f\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            15,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        // Some f-prefixed command should surface (foreach,
        // format, file…), confirming we fell through.
        assert!(
            labels.iter().any(|l| l.starts_with('f')),
            "expected at least one f-prefixed command via fallback; got {labels:?}",
        );
        // String's `length` subcommand should NOT be in the
        // result — we're past word-index 1.
        assert!(
            !labels.contains(&"length"),
            "should not surface `length` subcommand at word-index 2; got {labels:?}",
        );
    }

    #[test]
    fn subcommand_completion_skipped_when_command_has_no_subcommands() {
        // `puts hel` — `puts` declares no subcommands, so we
        // should fall through to command + proc completion (and
        // ideally find no commands starting with `hel`).
        let src = "proc helper {} {}\nputs hel\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            1,
            8,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        // The user proc `helper` should surface (fallback path).
        assert!(
            labels.contains(&"helper"),
            "expected `helper` proc via fallback; got {labels:?}",
        );
    }

    // switch completion
    //
    // When the partial starts with `-` and the surrounding
    // command's spec declares matching options, the completion
    // surface lists option names (not subcommands or built-ins).

    #[test]
    fn switch_completion_surfaces_options_for_dash_partial() {
        // `lsearch -n` — partial `-n`.  The `lsearch` spec
        // declares many `-...` options; expect at least one
        // starting with `-n` (`-nocase`).
        let src = "lsearch -n\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            10,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.iter().any(|l| l.starts_with("-n")),
            "expected at least one `-n*` switch; got {labels:?}",
        );
        // No unrelated commands / procs.
        assert!(
            !labels.iter().any(|l| !l.starts_with('-')),
            "all switch-completion items must start with '-'; got {labels:?}",
        );
    }

    #[test]
    fn switch_completion_lists_all_options_for_bare_dash() {
        // `lsearch -` — partial `-`, every option should
        // surface.
        let src = "lsearch -\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            9,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        // Every result must start with `-`.
        for l in &labels {
            assert!(l.starts_with('-'), "non-switch in result: {l}");
        }
        // Sorted.
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        assert_eq!(labels, sorted);
    }

    /// The labels offered at the `|` in `marked`, after tcltest's import.
    fn tcltest_labels(import: &str, marked: &str) -> Vec<String> {
        let marked = format!("package require tcltest\n{import}\n{marked}");
        let offset = marked.find('|').expect("a cursor");
        let source = marked.replacen('|', "", 1);
        let line = source[..offset].matches('\n').count();
        let column = offset - source[..offset].rfind('\n').map_or(0, |at| at + 1);
        completions(
            &source,
            u32::try_from(line).expect("a line"),
            u32::try_from(column).expect("a column"),
            &analyse(&source),
            Some(&CommandRegistry::build_default()),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|item| item.label)
        .collect()
    }

    #[test]
    fn an_imported_command_offers_what_its_qualified_name_offers() {
        let import = "namespace import ::tcltest::*";
        for (words, wanted) in [
            ("test a b -bo|", "-body"),
            ("test a b -returnCodes e|", "error"),
            ("test a b -setup {\n    set x 1\n} -bo|", "-body"),
            ("test a b \\\n    -setup {set x 1} \\\n    -bo|", "-body"),
            ("configure -verb|", "-verbose"),
        ] {
            let imported = tcltest_labels(import, words);
            assert!(
                imported.iter().any(|label| label == wanted),
                "{words}: {imported:?}"
            );
            let qualified = tcltest_labels("", &format!("::tcltest::{words}"));
            assert_eq!(imported, qualified, "{words}");
        }
    }

    #[test]
    fn a_name_no_import_holds_offers_no_options() {
        for import in [
            "",
            "namespace import ::tcltest::*\nnamespace forget ::tcltest::*",
            "namespace import ::tcltest::*\nproc test {args} {}",
            "namespace eval other {namespace import ::tcltest::*}",
        ] {
            let labels = tcltest_labels(import, "test a b -bo|");
            assert!(!labels.iter().any(|label| label == "-body"), "{import}");
        }
    }

    #[test]
    fn switch_completion_gates_options_by_package_version() {
        // `entry -placeholder` was introduced in Tk 8.7.  Completion must gate
        // it on the version resolved from `package require Tk <req>`.
        let registry = CommandRegistry::build_default();
        let older = "package require Tk 8.6\nentry .e -p\n";
        let a1 = analyse(older);
        let l1: Vec<String> = completions(
            older,
            1,
            11,
            &a1,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            !l1.iter().any(|l| l == "-placeholder"),
            "Tk 8.6 must not offer -placeholder: {l1:?}",
        );

        let newer = "package require Tk 8.7\nentry .e -p\n";
        let a2 = analyse(newer);
        let l2: Vec<String> = completions(
            newer,
            1,
            11,
            &a2,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            l2.iter().any(|l| l == "-placeholder"),
            "Tk 8.7 must offer -placeholder: {l2:?}",
        );
    }

    #[test]
    fn switch_completion_gates_options_by_dialect() {
        // `lsearch -stride` is Tcl 9.0+ (see the W004 diagnostic for the same
        // gate).  Completion must not suggest it under an older dialect, and
        // must once the document's dialect supports it.
        let registry = CommandRegistry::build_default();
        let src = "lsearch -s {a b} x\n";
        let a = analyse(src);
        let old: Vec<String> = completions(
            src,
            0,
            10,
            &a,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            !old.iter().any(|l| l == "-stride"),
            "tcl8.6 must not offer -stride: {old:?}",
        );
        let new: Vec<String> = completions(
            src,
            0,
            10,
            &a,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            new.iter().any(|l| l == "-stride"),
            "tcl9.0 must offer -stride: {new:?}",
        );
    }

    #[test]
    fn switch_completion_resolves_subcommand_scoped_options() {
        // `chan configure -inputmode` is a subcommand-scoped, Tcl 9.0+
        // option that lives only on the `configure` SubCommand's own table —
        // absent from `chan`'s top-level option table entirely.  Completion
        // must resolve the typed subcommand to find it, and still gate it by
        // dialect exactly like W004 does.
        let registry = CommandRegistry::build_default();
        let src = "chan configure $chan -i\n";
        let a = analyse(src);
        let old: Vec<String> = completions(
            src,
            0,
            23,
            &a,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            !old.iter().any(|l| l == "-inputmode"),
            "tcl8.6 must not offer -inputmode: {old:?}",
        );
        let new: Vec<String> = completions(
            src,
            0,
            23,
            &a,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            new.iter().any(|l| l == "-inputmode"),
            "tcl9.0 must offer -inputmode: {new:?}",
        );
    }

    #[test]
    fn command_completion_gates_commands_by_package_version() {
        // `ttk::button` needs Tk 8.5. On a tcl8.4 host the shipped Tk is
        // 8.4 (the §7.1 TracksBase pin) and a require cannot raise it —
        // not offered. On a tcl8.6 host the shipped Tk is 8.6 even when
        // the file writes `package require Tk 8.4` (a minimum, not a
        // downgrade) — offered; the old require-only floor wrongly hid it.
        let registry = CommandRegistry::build_default();
        let older = "package require Tk 8.4\nttk::b\n";
        let a1 = analyse(older);
        let l1: Vec<String> = completions(
            older,
            1,
            6,
            &a1,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            !l1.iter().any(|l| l == "ttk::button"),
            "a tcl8.4 host (Tk 8.4) must not offer ttk::button: {l1:?}",
        );

        let l1_86: Vec<String> = completions(
            older,
            1,
            6,
            &a1,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            l1_86.iter().any(|l| l == "ttk::button"),
            "a tcl8.6 host ships Tk 8.6; `require Tk 8.4` does not downgrade it: {l1_86:?}",
        );

        let newer = "package require Tk 8.5\nttk::b\n";
        let a2 = analyse(newer);
        let l2: Vec<String> = completions(
            newer,
            1,
            6,
            &a2,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .into_iter()
        .map(|i| i.label)
        .collect();
        assert!(
            l2.iter().any(|l| l == "ttk::button"),
            "Tk 8.5 must offer ttk::button: {l2:?}",
        );
    }

    // iRules event-name completion
    //
    // When the cursor sits at word-index 1 of an event-handler
    // command (the `when` iRules keyword carries
    // `Traits::IS_EVENT_HANDLER`), the completion surface lists
    // event names from the shared `EventRegistry`.

    fn irules_registry() -> CommandRegistry {
        let mut r = CommandRegistry::build_default();
        r.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
        r
    }

    #[test]
    fn event_completion_surfaces_when_handler_first_arg() {
        // `when HT` inside iRules — should list every event
        // starting with `HT` (HTTP_REQUEST, HTTP_RESPONSE, …).
        let src = "when HT\n";
        let analysis = analyse(src);
        let registry = irules_registry();
        let items = completions(
            src,
            0,
            7,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"HTTP_REQUEST"),
            "expected `HTTP_REQUEST`; got {labels:?}",
        );
        assert!(
            labels.iter().all(|l| l.starts_with("HT")),
            "all results should start with `HT`; got {labels:?}",
        );
    }

    #[test]
    fn event_completion_marks_detail_as_irules_event() {
        let src = "when CL\n";
        let analysis = analyse(src);
        let registry = irules_registry();
        let items = completions(
            src,
            0,
            7,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(
            items
                .iter()
                .all(|i| i.detail.as_deref() == Some("F5 iRules event")),
            "every event completion should be labelled as an iRules event; got {items:?}",
        );
    }

    #[test]
    fn event_completion_does_not_fire_in_plain_tcl_dialect() {
        // The default registry doesn't carry the `when` spec —
        // completion should fall through to plain command + proc
        // completion (which won't surface `HTTP_REQUEST`).
        let src = "when HT\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            7,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels.contains(&"HTTP_REQUEST"),
            "event completion should not fire outside iRules; got {labels:?}",
        );
    }

    #[test]
    fn event_completion_skipped_at_word_index_other_than_1() {
        // `when HTTP_REQUEST f` — word-index 2 (after the event
        // name).  Event completion must not fire.
        let src = "when HTTP_REQUEST f\n";
        let analysis = analyse(src);
        let registry = irules_registry();
        let items = completions(
            src,
            0,
            19,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels.iter().any(|l| l.contains("HTTP_REQUEST")),
            "event completion should not fire at word-index 2; got {labels:?}",
        );
    }

    // iRules `call PROC_NAME`
    //
    // When the cursor sits at word-index 1 of a command carrying
    // `Traits::INVOKES_USER_PROC` (today only the iRules `call`
    // command), the completion surface lists user-defined proc
    // names and excludes built-in commands.

    #[test]
    fn call_completion_surfaces_user_procs_at_word_index_1() {
        // Two user procs starting with `he`, plus one that
        // doesn't.  Built-in `puts` starts with `p` so won't
        // surface against `he` either way — but we use it as
        // additional cover.
        let src = "proc helper {} {}\nproc help_inner {} {}\nproc unrelated {} {}\ncall he\n";
        let analysis = analyse(src);
        let registry = irules_registry();
        let items = completions(
            src,
            3,
            7,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"helper") && labels.contains(&"help_inner"),
            "expected user procs `helper` and `help_inner`; got {labels:?}",
        );
        assert!(
            !labels.contains(&"unrelated"),
            "should filter on partial `he`; got {labels:?}",
        );
        // Every result must be a user proc — built-in commands
        // are excluded from the `call` context.
        for it in &items {
            assert_eq!(
                it.kind,
                CompletionKind::Function,
                "every call-completion item should be a Function; got {it:?}",
            );
        }
    }

    #[test]
    fn call_completion_does_not_fire_in_plain_tcl_dialect() {
        // Plain Tcl registry has no `call` spec — completion
        // should fall through to built-in + proc completion.
        let src = "proc helper {} {}\ncall help\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            1,
            9,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        // The user proc still appears via the fallback path.
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"helper"),
            "fallback should still surface `helper`; got {labels:?}",
        );
    }

    #[test]
    fn call_completion_excludes_builtin_commands() {
        // Built-in `puts` starts with `p`.  In a `call p`
        // context, the completion list should contain user
        // procs starting with `p` but never `puts`.
        let src = "proc parade {} {}\ncall p\n";
        let analysis = analyse(src);
        let registry = irules_registry();
        let items = completions(
            src,
            1,
            6,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"parade"), "{labels:?}");
        assert!(
            !labels.contains(&"puts"),
            "`puts` is a built-in; should not surface in `call` context: {labels:?}",
        );
    }

    #[test]
    fn tk_commands_only_offered_when_tk_is_loaded() {
        let registry = CommandRegistry::build_default();

        // Plain `.tcl` (tcl8.6) with no `package require Tk`: Tk widget
        // commands must NOT be offered, even though the registry knows them.
        let src = "butt\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            0,
            4,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels.contains(&"button"),
            "Tk `button` must not surface without `package require Tk`: {labels:?}",
        );

        // Once `package require Tk` is declared, `button` becomes available.
        let src = "package require Tk\nbutt\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            1,
            4,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"button"),
            "Tk `button` should surface after `package require Tk`: {labels:?}",
        );
    }

    #[test]
    fn tk_commands_offered_in_wish_tk_dialect() {
        // A `wish`-labelled document (`tk` dialect) is implicitly Tk-loaded.
        let registry = CommandRegistry::build_default();
        let src = "butt\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            0,
            4,
            &analysis,
            Some(&registry),
            None,
            crate::profile_for_dialect("tk"),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"button"),
            "Tk `button` should surface in the `tk` dialect: {labels:?}",
        );
    }

    /// The completion gate reads two placement queries: Tk names are offered where
    /// Tk is in the world (ambient, or required here) **and** the
    /// environment declares a Tk placement at all. The `wish` alias must
    /// answer identically to `tk` — it is the same environment row — and a
    /// vendor shell must refuse even with an explicit require.
    #[test]
    fn tk_completion_follows_the_placement_not_the_environment_name() {
        let registry = CommandRegistry::build_default();
        let offers = |src: &str, line: u32, character: u32, dialect: &str| {
            let analysis = analyse(src);
            completions(
                src,
                line,
                character,
                &analysis,
                Some(&registry),
                None,
                crate::profile_for_dialect(dialect),
            )
            .iter()
            .any(|item| item.label == "button")
        };
        // Ambient: `wish` under either spelling of its identity.
        assert!(offers("butt\n", 0, 4, "tk"), "tk");
        assert!(offers("butt\n", 0, 4, "wish"), "wish");
        // Hosted: offered only once this document requires it.
        assert!(!offers("butt\n", 0, 4, "tcl8.6"), "tcl8.6 bare");
        assert!(!offers("butt\n", 0, 4, "tcl"), "lenient sink bare");
        assert!(
            offers("package require Tk\nbutt\n", 1, 4, "tcl8.6"),
            "tcl8.6 with a require"
        );
        // Unhostable: a vendor shell declares no Tk placement, so a stray
        // require changes nothing.
        for shell in ["f5-iapps", "xilinx-eda-tcl", "bpf"] {
            assert!(
                !offers("package require Tk\nbutt\n", 1, 4, shell),
                "{shell}"
            );
        }
    }

    #[test]
    fn tk_commands_never_offered_in_irules() {
        // Even a stray `package require Tk` cannot make Tk valid in iRules —
        // the command is dialect-gated out.
        let registry = CommandRegistry::build_default();
        let src = "package require Tk\nbutt\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            1,
            4,
            &analysis,
            Some(&registry),
            None,
            tcl_dialect::DialectProfile::irules(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels.contains(&"button"),
            "Tk `button` must never surface in iRules: {labels:?}",
        );
    }

    #[test]
    fn call_completion_skipped_at_word_index_other_than_1() {
        // `call helper extra` — word-index 2.  Completion
        // should fall through to plain command + proc
        // completion (built-ins included).
        let src = "proc helper {} {}\ncall helper e\n";
        let analysis = analyse(src);
        let registry = irules_registry();
        let items = completions(
            src,
            1,
            14,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        // Plain fallback fires — any e-prefixed builtin
        // (`eval`, `exec`, `expr`, `error`…) should surface.
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.iter().any(|l| l.starts_with('e') && *l != "helper"),
            "fallback should surface some e-prefixed built-in at word-index 2; got {labels:?}",
        );
    }

    // -- subcommand argument-value completion ----

    #[test]
    fn string_is_completes_character_classes() {
        // `string is a` — cursor at the class arg (word 2);
        // expect the `a*` classes (alnum, alpha, ascii).
        let src = "string is a\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            11,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"alnum"), "{labels:?}");
        assert!(labels.contains(&"alpha"), "{labels:?}");
        assert!(labels.contains(&"ascii"), "{labels:?}");
        // Every result is an enum value, not a proc / command.
        for it in &items {
            assert_eq!(it.kind, CompletionKind::EnumValue, "{it:?}");
        }
        // Non-`a` classes filtered out.
        assert!(!labels.contains(&"digit"), "{labels:?}");
    }

    #[test]
    fn string_is_lists_all_classes_with_empty_partial() {
        // `string is ` — cursor just past the space, empty
        // partial → all 22 character classes.
        let src = "string is \n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            10,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"boolean"), "{labels:?}");
        assert!(labels.contains(&"wordchar"), "{labels:?}");
        assert!(
            labels.len() >= 20,
            "expected the full class set; got {labels:?}"
        );
        // Sorted.
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        assert_eq!(labels, sorted);
    }

    #[test]
    fn string_is_class_detail_is_surfaced() {
        let src = "string is alnum\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            15,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let alnum = items.iter().find(|i| i.label == "alnum").expect("alnum");
        assert!(
            alnum
                .detail
                .as_deref()
                .unwrap_or("")
                .contains("alphabet or digit"),
            "{alnum:?}",
        );
    }

    #[test]
    fn subcommand_without_arg_values_falls_through() {
        // `string length x` — `length` has no arg_values, so
        // word-index 2 falls through to plain completion (no
        // enum-value items).
        let src = "string length x\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            15,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(
            items.iter().all(|i| i.kind != CompletionKind::EnumValue),
            "no enum-value completions expected; got {items:?}",
        );
    }

    // workspace-index: cross-document proc completion

    #[test]
    fn workspace_procs_surface_in_completion() {
        use crate::workspace_index::WorkspaceIndex;
        // Current doc defines `local_proc`; a sibling doc
        // defines `shared_helper`.  Completing `s` should
        // surface the cross-document proc.
        let cur_src = "proc local_proc {} {}\ns\n";
        let cur = analyse(cur_src);
        let other = analyse("proc shared_helper {} {}\n");
        let index = WorkspaceIndex::from_documents([
            ("file:///cur.tcl", &cur),
            ("file:///other.tcl", &other),
        ]);
        let items = completions(
            cur_src,
            1,
            1,
            &cur,
            None,
            Some(&index),
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"shared_helper"),
            "expected cross-doc proc; got {labels:?}",
        );
        // It's tagged as a workspace proc in the detail.
        let helper = items.iter().find(|i| i.label == "shared_helper").unwrap();
        assert!(
            helper.detail.as_deref().unwrap_or("").contains("workspace"),
            "{helper:?}",
        );
        assert!(helper.sort_text.as_deref().unwrap_or("").starts_with("C0_"));
    }

    #[test]
    fn workspace_procs_do_not_duplicate_local_procs() {
        use crate::workspace_index::WorkspaceIndex;
        // Both the current doc and the index contain `greet`.
        // The result must list `greet` once (the local entry).
        let cur_src = "proc greet {} {}\ngr\n";
        let cur = analyse(cur_src);
        let index = WorkspaceIndex::from_documents([("file:///cur.tcl", &cur)]);
        let items = completions(
            cur_src,
            1,
            2,
            &cur,
            None,
            Some(&index),
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let count = items.iter().filter(|i| i.label == "greet").count();
        assert_eq!(count, 1, "{items:?}");
    }

    #[test]
    fn option_enum_value_completion_offers_members() {
        // `button .b -relief ra` — cursor on the value word after a closed-set
        // option offers the relief members, filtered by the partial.
        let src = "button .b -relief ra";
        let cur = analyse(src);
        let registry = CommandRegistry::build_default();
        let col = u32::try_from(src.len()).unwrap();
        let items = completions(
            src,
            0,
            col,
            &cur,
            Some(&registry),
            None,
            crate::profile_for_dialect("tk"),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"raised"),
            "expected `raised` among relief completions; got {labels:?}"
        );
    }

    #[test]
    fn workspace_none_keeps_single_doc_behaviour() {
        let cur_src = "proc greet {} {}\ngr\n";
        let cur = analyse(cur_src);
        let items = completions(
            cur_src,
            1,
            2,
            &cur,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["greet"], "{labels:?}");
    }

    /// iRule event snippet labels surfaced at a cursor.
    fn irule_snippet_labels(
        src: &str,
        line: u32,
        character: u32,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Vec<String> {
        let analysis = analyse(src);
        let registry = irules_registry();
        completions(
            src,
            line,
            character,
            &analysis,
            Some(&registry),
            None,
            dialect,
        )
        .into_iter()
        .filter(|i| i.label.starts_with("iRule"))
        .map(|i| i.label)
        .collect()
    }

    #[test]
    fn irules_event_snippets_surface_at_top_level() {
        // `irule` partial at a top-level command position in the iRules
        // dialect, including canonicalised legacy aliases, offers every
        // event template.
        for dialect in ["f5-irules", "irules", "tcl-irule"] {
            let labels = irule_snippet_labels(
                "irule",
                0,
                5,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                labels.iter().any(|l| l == "iRule RULE_INIT"),
                "{dialect}: expected RULE_INIT; got {labels:?}",
            );
            assert!(
                labels.iter().any(|l| l == "iRule HTTP_REQUEST"),
                "{dialect}: expected HTTP_REQUEST; got {labels:?}",
            );
        }
    }

    #[test]
    fn completion_builds_resolved_event_facts_once_per_request() {
        let before = crate::irules_context::expensive_build_count();
        let labels = irule_snippet_labels("irule", 0, 5, tcl_dialect::DialectProfile::irules());
        assert!(labels.iter().any(|label| label == "iRule RULE_INIT"));
        assert_eq!(
            crate::irules_context::expensive_build_count(),
            before + 1,
            "completion must reuse one precomputed identity/boundary inventory"
        );
    }

    #[test]
    fn irules_snippets_decline_for_already_declared_event() {
        // `when RULE_INIT { }` already declared → the RULE_INIT template
        // drops out, but other event templates remain.
        let src = "when RULE_INIT {\n}\nirule";
        let labels = irule_snippet_labels(src, 2, 5, tcl_dialect::DialectProfile::irules());
        assert!(
            !labels.iter().any(|l| l == "iRule RULE_INIT"),
            "RULE_INIT already declared, should decline; got {labels:?}",
        );
        assert!(
            labels.iter().any(|l| l == "iRule HTTP_REQUEST"),
            "HTTP_REQUEST not declared, should remain; got {labels:?}",
        );
    }

    #[test]
    fn irules_event_snippets_suppressed_inside_when_body() {
        // Cursor inside a `when HTTP_REQUEST { }` body → the top-level
        // guard suppresses every event template.
        let src = "when HTTP_REQUEST {\n    irule\n}\n";
        let labels = irule_snippet_labels(src, 1, 9, tcl_dialect::DialectProfile::irules());
        assert!(
            labels.is_empty(),
            "event templates must not offer inside a when block; got {labels:?}",
        );
    }

    #[test]
    fn irules_snippets_hidden_in_plain_tcl_dialect() {
        // Same source, but the `tcl8.6` dialect carries no iRule
        // templates at all.
        let labels = irule_snippet_labels(
            "irule",
            0,
            5,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(labels.is_empty(), "got {labels:?}");
    }

    // The shared candidate filter (prefix path + fuzzy fallback).

    #[test]
    fn filter_candidates_prefix_path_keeps_input_order() {
        let FilteredCandidates { candidates, fuzzy } =
            filter_candidates("alpha", vec!["delta", "alpha", "beta", "alphabet"], |n| *n);
        assert!(!fuzzy);
        assert_eq!(candidates, vec!["alpha", "alphabet"]);
    }

    #[test]
    fn filter_candidates_empty_partial_keeps_everything() {
        let FilteredCandidates { candidates, fuzzy } =
            filter_candidates("", vec!["b", "a"], |n| *n);
        assert!(!fuzzy);
        assert_eq!(candidates, vec!["b", "a"]);
    }

    #[test]
    fn filter_candidates_no_fallback_for_one_char_fragment() {
        let FilteredCandidates { candidates, fuzzy } =
            filter_candidates("q", vec!["set", "puts"], |n| *n);
        assert!(!fuzzy);
        assert!(candidates.is_empty());
    }

    #[test]
    fn filter_candidates_fuzzy_ranks_by_distance_then_name() {
        // No candidate prefix-matches `abcdef`; `zbcdef` is one edit
        // away, `abcdxy` two — distance outranks the name order.
        let FilteredCandidates { candidates, fuzzy } =
            filter_candidates("abcdef", vec!["abcdxy", "zbcdef", "qqqqqq"], |n| *n);
        assert!(fuzzy);
        assert_eq!(candidates, vec!["zbcdef", "abcdxy"]);
    }

    #[test]
    fn filter_candidates_fuzzy_cap_respected() {
        // Nine candidates all one edit from `az` — the fallback caps
        // at MAX_FUZZY_SUGGESTIONS, keeping the name-order head.
        let names = vec!["aa", "ab", "ac", "ad", "ae", "af", "ag", "ah", "ai"];
        let FilteredCandidates { candidates, fuzzy } = filter_candidates("az", names, |n| *n);
        assert!(fuzzy);
        assert_eq!(candidates.len(), MAX_FUZZY_SUGGESTIONS);
        assert_eq!(candidates[0], "aa");
        assert!(!candidates.contains(&"ai"), "cap should drop the tail");
    }

    #[test]
    fn filter_candidates_fuzzy_respects_distance_budget() {
        // `xyzzy` is beyond the scaled edit budget of every candidate.
        let FilteredCandidates { candidates, fuzzy } =
            filter_candidates("xyzzy", vec!["set", "puts"], |n| *n);
        assert!(!fuzzy);
        assert!(candidates.is_empty());
    }

    // Pinned prefix lists — the byte-identical contract for fragments
    // that match something.

    #[test]
    fn prefix_proc_list_pinned() {
        let src = "proc alpha {} {}\nproc beta {} {}\nal\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            2,
            2,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["alpha"]);
        assert_eq!(items[0].insert_text, "::alpha");
        assert_eq!(
            items[0].filter_text, None,
            "prefix matches stay undecorated"
        );
    }

    #[test]
    fn prefix_subcommand_list_pinned() {
        let src = "string to\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            9,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["tolower", "totitle", "toupper"]);
        assert!(items.iter().all(|i| i.filter_text.is_none()));
    }

    // Fuzzy fallback behaviour through the public entry point.

    #[test]
    fn fuzzy_fallback_offers_lsearch_for_lsaerch() {
        let src = "lsaerch\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            7,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let lsearch = items
            .iter()
            .find(|i| i.label == "lsearch")
            .unwrap_or_else(|| panic!("expected fuzzy lsearch, got {items:?}"));
        // Decorated so editors neither hide nor re-order the item.
        assert_eq!(lsearch.filter_text.as_deref(), Some("lsaerch"));
        assert_eq!(lsearch.sort_text.as_deref(), Some("F00_lsearch"));
    }

    #[test]
    fn fuzzy_fallback_skips_one_char_fragment() {
        // `q` prefix-matches no command and is below the fragment
        // minimum — the response stays empty rather than fuzzing.
        let src = "q\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            1,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(items.is_empty(), "got {items:?}");
    }

    #[test]
    fn fuzzy_subcommand_offers_length_for_lenght() {
        let src = "string lenght\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            13,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["length"], "typo'd subcommand fragment");
        assert_eq!(items[0].filter_text.as_deref(), Some("lenght"));
    }

    #[test]
    fn fuzzy_switch_offers_nocase_for_ncoase() {
        let src = "lsort -ncoase\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            0,
            13,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let nocase = items
            .iter()
            .find(|i| i.label == "-nocase")
            .unwrap_or_else(|| panic!("expected fuzzy -nocase, got {items:?}"));
        // The filter text carries the dash, matching the replaced range.
        assert_eq!(nocase.filter_text.as_deref(), Some("-ncoase"));
        let edit = nocase.text_edit.as_ref().expect("switch replace edit");
        assert_eq!(edit.new_text, "-nocase");
    }

    #[test]
    fn fuzzy_variable_offers_banana_for_bnaana() {
        let src = "set apple 1\nset banana 2\nputs $bnaana\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            2,
            12,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["$banana"], "typo'd variable fragment");
        // Sigil included, matching the replaced `$…` range.
        assert_eq!(items[0].filter_text.as_deref(), Some("$bnaana"));
        let edit = items[0].text_edit.as_ref().expect("variable replace edit");
        assert_eq!(edit.new_text, "$banana");
    }

    #[test]
    fn fuzzy_array_element_offers_key_for_kye() {
        let src = "set arr(key) 1\nset v $arr(kye\n";
        let analysis = analyse(src);
        let items = completions(
            src,
            1,
            14,
            &analysis,
            None,
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["$arr(key)"], "typo'd array index");
        assert_eq!(items[0].filter_text.as_deref(), Some("$arr(kye"));
    }

    #[test]
    fn fuzzy_method_surfaces_when_response_would_be_empty() {
        // `$d brk` — no method prefix-matches and no command comes
        // within the edit budget, so the response-level fallback offers
        // the instance's `bark`.
        let src = "oo::class create Dog {\n    method bark {} {}\n    method beg {} {}\n}\nset d [Dog new]\n$d brk\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            5,
            6,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let bark = items
            .iter()
            .find(|i| i.label == "bark")
            .unwrap_or_else(|| panic!("expected fuzzy bark, got {items:?}"));
        assert!(
            bark.detail.as_deref().unwrap_or("").starts_with("method"),
            "method item expected, got {:?}",
            bark.detail,
        );
    }

    #[test]
    fn method_typo_does_not_hijack_command_prefix_matches() {
        // `$d xy` — no method prefix-matches, but the proc `xyz` does;
        // the fall-through command/proc list must stay exactly as
        // before (no fuzzy methods creep in alongside it).
        let src = "oo::class create Dog {\n    method xx {} {}\n}\nproc xyz {} {}\nset d [Dog new]\n$d xy\n";
        let analysis = analyse(src);
        let registry = CommandRegistry::build_default();
        let items = completions(
            src,
            5,
            5,
            &analysis,
            Some(&registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"xyz"), "prefix proc expected: {labels:?}");
        assert!(
            !labels.contains(&"xx"),
            "fuzzy method must not pad a prefix-matching response: {labels:?}",
        );
        assert!(items.iter().all(|i| i.filter_text.is_none()));
    }

    #[test]
    fn invoked_proc_completions_fuzzy_falls_back() {
        let src = "proc greet {} {}\nproc shout {} {}\n";
        let analysis = analyse(src);
        // Prefix path unchanged…
        let items = invoked_proc_completions(&analysis, "gre");
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["greet"]);
        assert!(items[0].filter_text.is_none());
        // …and the typo'd fragment falls back to the closest proc.
        let items = invoked_proc_completions(&analysis, "gret");
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["greet"]);
        assert_eq!(items[0].filter_text.as_deref(), Some("gret"));
    }

    // Dialect-profile availability (dialect-profile-model.md): the §5.1
    // available_subcommands gap and the §5.2 option semantics in
    // completion.

    #[test]
    fn subcommand_completion_is_version_gated_by_the_profile() {
        let src = "dict \n";
        let analysis = analyse(src);
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        // 8.6 buffer: 9.0-only subcommands are not offered.
        let items = completions(
            src,
            0,
            5,
            &analysis,
            Some(registry),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"get"), "{labels:?}");
        assert!(
            !labels.contains(&"getwithdefault"),
            "dict getwithdefault is 9.0+ and must not be offered under tcl8.6: {labels:?}"
        );
        // 9.0 buffer: it is offered.
        let registry90 = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
        let items90 = completions(
            src,
            0,
            5,
            &analysis,
            Some(registry90),
            None,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let labels90: Vec<&str> = items90.iter().map(|i| i.label.as_str()).collect();
        assert!(labels90.contains(&"getwithdefault"), "{labels90:?}");
    }

    #[test]
    fn command_completion_uses_profile_availability() {
        let src = "dic\n";
        let analysis = analyse(src);
        // iApps ride the `f5-tcl` trunk — a fork of Tcl at 8.4.6
        // (measured, bigip-irule-parser-measurements.md §4a: `dict` fails
        // in `IAppImplementation`) — so `dict` is NOT offered there…
        let registry = tcl_registry::model::ingress::static_context_for("f5-iapps").commands();
        let items = completions(
            src,
            0,
            3,
            &analysis,
            Some(registry),
            None,
            tcl_registry::model::ingress::resolve_environment("f5-iapps").analyser_profile(),
        );
        assert!(
            !items.iter().any(|i| i.label == "dict"),
            "dict must not be offered under f5-iapps (8.4.6 trunk, measured)"
        );
        // …while the banned iRules commands never surface there.
        let irules_reg = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let exec_src = "exe\n";
        let exec_analysis = analyse(exec_src);
        let irules_items = completions(
            exec_src,
            0,
            3,
            &exec_analysis,
            Some(irules_reg),
            None,
            tcl_dialect::DialectProfile::irules(),
        );
        assert!(
            !irules_items.iter().any(|i| i.label == "exec"),
            "exec is banned in iRules and must not be completed"
        );
    }

    #[test]
    fn switch_option_completion_respects_profile_gating() {
        // Option completion under f5-iapps follows the measured fork:
        // F5 reclassification (measurements §4/§4a,
        // `docs/design/f5/bigip-irule-parser-measurements.md`) — the iApps
        // host is the 8.4.6 `f5-tcl` fork, not the falsified 8.5.13
        // hypothesis, so the 8.5+ `switch -nocase` is not offered
        // there, and the 9.0-only `regsub
        // -command` stays out. The 8.4-real `-exact` is offered, so
        // the composed vendor mask keeps working.
        let src = "switch -\n";
        let analysis = analyse(src);
        let registry = tcl_registry::model::ingress::static_context_for("f5-iapps").commands();
        let items = completions(
            src,
            0,
            8,
            &analysis,
            Some(registry),
            None,
            tcl_registry::model::ingress::resolve_environment("f5-iapps").analyser_profile(),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"-exact"),
            "switch -exact is 8.4 core, offered under f5-iapps: {labels:?}"
        );
        assert!(
            !labels.contains(&"-nocase"),
            "switch -nocase is 8.5+ and the iApps host is a measured 8.4.6 fork: {labels:?}"
        );

        let src9 = "regsub -\n";
        let analysis9 = analyse(src9);
        let items9 = completions(
            src9,
            0,
            8,
            &analysis9,
            Some(registry),
            None,
            tcl_registry::model::ingress::resolve_environment("f5-iapps").analyser_profile(),
        );
        let labels9: Vec<&str> = items9.iter().map(|i| i.label.as_str()).collect();
        assert!(
            !labels9.contains(&"-command"),
            "regsub -command is 9.0-only, hidden under f5-iapps: {labels9:?}"
        );
    }
}
