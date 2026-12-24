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

//! Bounded String reporting for recorded command aliases and renames.
//!
//! [`walk`] follows representable `command_aliases` / `alias_offsets` and
//! `renamed_commands` / `rename_offsets` under one lexical reporting model.
//! The latest eligible event selects a hop. A rename retains its reporting
//! as-of time; an alias retains late target-name lookup. [`Indirection`] is a
//! target label and comparison projection, not an original Native name input,
//! current callable, implementation allocation or reached handler receipt.
//!
//! The walk refuses self-aliases and captured-prefix chains that its String-only
//! result cannot express, and is bounded by [`MAX_COMMAND_NAME_HOPS`]. Original
//! effective-argv and callback source owners retain captured operands separately.
//!
//! [`in_effect`] and [`in_effect_within`] order events within a written body.
//! Their convenience for records outside that body is a lexical reporting
//! assumption. It does not prove that all top-level statements ran before the
//! body entered: genuine calls can occur before a later source mutation.
//!
//! Native and hosted consumers require the independent original positioned
//! command-binding or conditional source issuer appropriate to their purpose.
//! Readonly schema, class, receiver and callback consumers retain complete
//! original image/configuration/context, canonical declarations and explicit
//! applicability obligations. A reporting chain cannot restore their known
//! deletion/replacement refusal or grant execution, Normal completion or edits.
//! See `docs/design/contracts/command-alias-resolution.md` for the purpose table.

use std::collections::HashMap;

use tcl_lexer::Span;

use super::types::AnalysisResult;

/// Maximum command-name hops [`walk`] follows.
pub const MAX_COMMAND_NAME_HOPS: u8 = 8;

/// Which kind of command-table mutation the last hop of a chain crossed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastHop {
    /// `rename OLD NEW` — the definition keeps its original identity and the
    /// source name is vacated, so a consumer may treat a *rename source* as
    /// still denoting the thing it named.
    Rename,
    /// `interp alias {} ALIAS {} TARGET` — re-resolved by name on every
    /// invocation, so the terminal name must itself be a live command.
    Alias,
}

/// Where a written command name ends up after following the command table's
/// recorded `rename` / `interp alias` indirection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indirection {
    /// The canonical name the chain terminates on.
    pub target: String,
    /// Selected authored alias target slot, independent of its reported name.
    /// This is not an entered lookup or a physical command identity.
    pub target_source_name: Option<tcl_binding::signature_scan::scope::SignatureSourceCommand>,
    /// The kind of the final hop — see [`LastHop`].
    pub last_hop: LastHop,
    /// The latest offset among the statements the chain crossed: the whole
    /// chain is in effect at a call site only once *this* offset is
    /// ([`in_effect`]).
    pub established: u32,
    /// The point in the document at which [`Self::target`]'s own definition
    /// must be resolved — the *as-of* time the chain's last hop fixed.
    ///
    /// A `rename` hands over the command **object**, so the terminal name has
    /// to be read as the table stood *at the rename*: after `proc p {} {return
    /// first}; rename p oldp; proc p {} {return second}`, `oldp` still runs the
    /// first definition (oracle in the module docs), and resolving `::p`
    /// against the final proc table would answer with the second.  An
    /// `interp alias` re-resolves its target by name on every invocation, so
    /// there the as-of time is the call site's own offset and this field
    /// carries the `call_off` the walk was given.
    pub resolve_at: u32,
}

impl Indirection {
    /// Checked global spelling for a retained alias target, or the existing
    /// compatibility key for a legacy rename/interpreter-domain record.
    /// Retained alias reports never substitute for written lookup input.
    #[must_use]
    pub fn lookup_spelling(&self) -> Option<std::borrow::Cow<'_, str>> {
        match &self.target_source_name {
            Some(name) => name.source_spelling().map(Into::into),
            None => Some(self.target.as_str().into()),
        }
    }
}

/// Whether an indirection established at `established` is observably in
/// effect by the time the call at `call_off` runs.
///
/// Order-gated by offset, with one exception: a statement written *outside*
/// the definition body that is executing at `call_off` has already run,
/// because the whole file loads — running every top-level statement — before
/// any body runs, so a rename written after a method that uses it is still in
/// effect when that method executes.
///
/// The exception does **not** extend to a mutation that is itself a statement
/// of that same body: there it is an ordinary statement of the running script
/// and the offsets are in genuine execution order (oracle in
/// [`AnalysisResult::proc_def_in_effect_at`], whose `proc` timeline obeys the
/// identical rule).  Bodies nest, so "that same body" means the innermost
/// recorded body containing `call_off`; a mutation sitting in some *other*
/// proc's body stays leniently in effect, since whether that proc ever runs is
/// not statically decidable.
#[must_use]
pub fn in_effect(result: &AnalysisResult, established: u32, call_off: u32) -> bool {
    in_effect_within(
        established,
        call_off,
        result.innermost_definition_body_span(call_off),
    )
}

/// [`in_effect`]'s rule, stated over the two facts it actually needs, for a
/// consumer that cannot hold the whole [`AnalysisResult`].
///
/// `enclosing_body` is the innermost recorded proc/class body span containing
/// `call_off` (`None` when `call_off` is top-level) — exactly what
/// [`AnalysisResult::innermost_definition_body_span`] returns, and the only
/// thing [`in_effect`] reads out of the result.
///
/// Exists so the cross-document tier can apply the *identical* execution-order
/// rule from facts it stores per row (`tcl_lsp_core`'s
/// `WorkspaceGlobImport::enclosing_body`) instead of a weaker plain-offset
/// comparison: an import written inside a proc body genuinely does observe a
/// top-level `namespace export` written *later* in the same file, because the
/// whole file loads before any body runs. A tier that compared offsets alone
/// would reject that export and lose a real imported alias.
#[must_use]
pub fn in_effect_within(established: u32, call_off: u32, enclosing_body: Option<Span>) -> bool {
    if established < call_off {
        return true;
    }
    enclosing_body.is_some_and(|body| !(body.start() <= established && established < body.end()))
}

/// Whether a statement at `established` **certainly** ran before the one at
/// `call_off`: [`in_effect_within`], except that a statement inside a body
/// counts only for a later point of that same body. Nothing proves that
/// another body ever ran.
#[must_use]
pub fn surely_in_effect_within(
    established: u32,
    established_body: Option<Span>,
    call_off: u32,
    enclosing_body: Option<Span>,
) -> bool {
    match established_body {
        None => in_effect_within(established, call_off, enclosing_body),
        Some(body) => enclosing_body == Some(body) && established < call_off,
    }
}

/// The binding a command name's slot holds, as of `as_of` — the later of its
/// `rename` and `interp alias` records among those already in effect.
///
/// Both maps may carry the same key: `rename a x` then `interp alias {} x {}
/// b` leaves `x` with a rename record *and* an alias record, and only the
/// offsets say which one the slot actually holds (oracle in the module docs:
/// the alias wins, because it ran last).  Reading one map before the other
/// would silently prefer whichever kind the code happened to check first.
fn latest_binding<'a>(result: &'a AnalysisResult, key: &str, as_of: u32) -> Option<Binding<'a>> {
    let rename = result
        .renamed_commands
        .get(key)
        .zip(result.rename_offsets.get(key))
        .map(|(old, &at)| Binding {
            kind: LastHop::Rename,
            source: std::borrow::Cow::Borrowed(old.as_str()),
            source_name: None,
            at,
            prepends_args: false,
        });
    let alias = result
        .command_aliases
        .get(key)
        .zip(result.alias_offsets.get(key))
        .and_then(|(alias, &at)| {
            let policy = result.resolved_profile().and_then(|profile| {
                tcl_native_model::InvocationDialect::of_profile(profile).authored_name_policy()
            });
            Some(Binding {
                kind: LastHop::Alias,
                source: alias.target.reported_global_key(policy)?,
                source_name: alias.target.selected_global_name(policy),
                at,
                prepends_args: !alias.extras.is_empty(),
            })
        });
    [rename, alias]
        .into_iter()
        .flatten()
        .filter(|b| in_effect(result, b.at, as_of))
        .max_by_key(|b| b.at)
}

/// One command-table binding as [`latest_binding`] resolved it.
struct Binding<'a> {
    kind: LastHop,
    /// Where the name's contents came from: the rename's `OLD` word, or the
    /// alias's target command.
    source: std::borrow::Cow<'a, str>,
    source_name: Option<tcl_binding::signature_scan::scope::SignatureSourceCommand>,
    /// Offset of the statement that installed it.
    at: u32,
    /// Whether an alias binds leading arguments (never true for a rename).
    prepends_args: bool,
}

/// Follow `written`'s `rename` / `interp alias` chain as observed by a call
/// at `call_off`, returning where it terminates — or `None` when the word
/// names no mutated command, when the chain is not yet in effect, or when it
/// crosses an argument-prepending alias.
///
/// `canonicalise` maps a written name onto the identity the caller keys its
/// own tables by; pass a plain qualifier for command names, or a class-name
/// resolver for the class tables (which is what
/// `diagnostics::var_command::class_reachable_by_indirection` does).  The
/// maps and retained hop targets already carry constructed keys. Only the
/// initial written name is canonicalised; later hops retain literal colons.
///
/// Cost is `O(MAX_COMMAND_NAME_HOPS)` hash lookups — no scan of the
/// invocation list or of the source, so this is safe on a per-request LSP
/// path.
#[must_use]
pub fn walk(
    result: &AnalysisResult,
    written: &str,
    call_off: u32,
    canonicalise: &dyn Fn(&str) -> String,
) -> Option<Indirection> {
    walk_constructed(result, canonicalise(written), call_off)
}

fn walk_constructed(
    result: &AnalysisResult,
    mut cur: String,
    call_off: u32,
) -> Option<Indirection> {
    let mut hopped = false;
    let mut last_hop = LastHop::Rename;
    let mut established = 0u32;
    // The as-of time each further hop is read at.  A rename freezes it to the
    // rename's own offset (the object handed over is the one the source name
    // held *then*); an alias releases it back to the call, since it re-resolves
    // its target by name every time it fires.
    let mut as_of = call_off;
    let mut target_source_name: Option<tcl_binding::signature_scan::scope::SignatureSourceCommand> =
        None;
    for _ in 0..MAX_COMMAND_NAME_HOPS {
        if let Some(expected) = &target_source_name {
            if let Some(alias) = result.command_aliases.get(&cur) {
                // A reported colon boundary can name distinct authored slots.
                // Only the exact retained publication can continue this hop.
                if alias.source_name.as_ref() != Some(expected) {
                    return None;
                }
            } else if result.renamed_commands.contains_key(&cur)
                && expected.source_spelling().is_none()
            {
                // The legacy rename inventory carries only reported strings.
                return None;
            }
        }
        let Some(binding) = latest_binding(result, &cur, as_of) else {
            return hopped.then_some(Indirection {
                target: cur,
                target_source_name,
                last_hop,
                established,
                resolve_at: as_of,
            });
        };
        if binding.prepends_args {
            return None;
        }
        let source = binding.source.into_owned();
        if source == cur {
            return None;
        }
        established = established.max(binding.at);
        as_of = match binding.kind {
            LastHop::Rename => binding.at,
            LastHop::Alias => call_off,
        };
        cur = source;
        target_source_name = binding.source_name;
        // A rename destination is a live command name in its own right — the
        // definition just keeps its original identity — so a chain ending
        // there is back on the rename-chase rule.
        last_hop = binding.kind;
        hopped = true;
    }
    None
}

/// How a name found by [`names_reaching`] reaches the queried definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reaching {
    /// The offset from which the whole chain is in effect — a call site
    /// earlier than this is not reached by it ([`in_effect`]).
    pub established: u32,
    /// The as-of time at which the terminal name's definition must be read to
    /// decide *which* declaration of it this chain actually captured
    /// ([`Indirection::resolve_at`]).
    ///
    /// `None` when the chain's final hop was an alias: an alias re-resolves
    /// its target by name at every invocation, so the as-of time is each call
    /// site's own offset rather than one fixed point.
    pub resolve_at: Option<u32>,
}

/// Every written command name whose indirection chain terminates on
/// `target`, paired with how it gets there ([`Reaching`]).
/// `target` and the retained mutation-map keys are already constructed keys.
///
/// The reverse of [`walk`], for consumers that start from a definition rather
/// than from a call site — find-references has to attribute a call spelled
/// through a live alias (`interp alias {} sayHi {} greet` makes `[sayHi]` a
/// call site of `greet`) to the proc it really reaches.
///
/// The name alone is not the answer: when the terminal name has been
/// redeclared, only *one* of its declarations is the one the chain captured,
/// so [`Reaching::resolve_at`] is carried back for the caller to check the
/// identity against ([`AnalysisResult::proc_def_in_effect_at`]).
///
/// Built by walking each recorded alias / rename name once, so the cost is
/// `O((aliases + renames) × MAX_COMMAND_NAME_HOPS)` — bounded by the size of
/// two normally-tiny maps, never by the number of invocations or the size of
/// the tree.  The `call_off` used for the walk's own order gate is
/// [`u32::MAX`] (every fact in effect); the caller re-gates each candidate
/// call site against [`Reaching::established`] with [`in_effect`], which is
/// what keeps a call written *before* the alias out of the set.
#[must_use]
pub fn names_reaching(
    result: &AnalysisResult,
    target: &str,
    _canonicalise: &dyn Fn(&str) -> String,
) -> HashMap<String, Reaching> {
    let canonical_target = target;
    let mut out = HashMap::new();
    let names = result
        .renamed_commands
        .keys()
        .chain(result.command_aliases.keys());
    for name in names {
        let Some(hop) = walk_constructed(result, name.clone(), u32::MAX) else {
            continue;
        };
        if hop.target == canonical_target {
            out.insert(
                name.clone(),
                Reaching {
                    established: hop.established,
                    resolve_at: match hop.last_hop {
                        LastHop::Rename => Some(hop.resolve_at),
                        LastHop::Alias => None,
                    },
                },
            );
        }
    }
    out
}
