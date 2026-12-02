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

//! Private, undocumented `::tcl::` implementation namespaces.
//!
//! Real Tcl backs a handful of built-in ensemble commands with a private
//! sub-namespace under `::tcl::` — `dict create` is implemented by
//! `::tcl::dict::create`, `string totitle` by `::tcl::string::totitle`, and
//! so on. These namespaces are undocumented internals: calling into them
//! directly works (confirmed against tclsh 8.6/9.0 — see the `analyser`
//! diagnostic that consumes this table), but it is never a documented or
//! supported way to write Tcl, and membership churns release to release
//! (confirmed against the 8.4.20/8.6.16/9.0.4 C sources and live tclsh — for
//! example `::tcl::zlib` does not exist on every 8.6 build).
//!
//! Because of that churn, and because none of this is a documented
//! contract, this table does not model per-version availability the way an
//! ordinary [`crate::spec::CommandSpec`] does. It exists purely to drive a
//! single generic "this is a private implementation namespace, use the
//! public command instead" diagnostic.
//!
//! What it *does* model, per namespace, is how far the "private" claim
//! actually reaches — see [`TailRule`]. `::tcl::chan` is the namespace
//! where that matters: tcllib publishes fourteen **public, documented**
//! packages into it (`tcl::chan::memchan`, `tcl::chan::fifo`, …, the whole
//! of `tcllib-2.0/modules/virtchannel_base`), so "anything under
//! `::tcl::chan` is private" is simply false there.

use tcl_dialect::model::{SurfaceQuery, surface_admits};

/// How far a private namespace's claim over its members reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailRule {
    /// Every member of the namespace is core implementation detail:
    /// `::tcl::clock::GetSystemTimeZone` is as private as
    /// `::tcl::clock::format`, and nothing public is published there.
    Whole,
    /// The namespace is *shared* — Tcl's own ensemble implementation lives
    /// there, but public third-party packages publish commands alongside
    /// it. Only a tail that is a genuine subcommand of the public ensemble
    /// (for the active dialect) is the private backing; every other tail is
    /// somebody else's public command and is left alone.
    EnsembleSubcommandsOnly,
}

/// One private `::tcl::` ensemble-backing sub-namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateTclNamespace {
    /// The bare segment under `::tcl::`, which doubles as the public
    /// ensemble command it backs (`dict` backs both `::tcl::dict::*` and
    /// the public `dict` command).
    pub namespace: &'static str,
    /// How far this namespace's privacy claim reaches.
    pub tail_rule: TailRule,
}

/// The installed Tcl implementation namespace rows.
#[must_use]
pub fn private_tcl_namespaces() -> &'static [PrivateTclNamespace] {
    crate::try_installed()
        .and_then(|set| set.surface("tcl"))
        .map_or(&[], |surface| surface.hooks.private_namespaces)
}

/// A direct call into one of [`private_tcl_namespaces`], classified from a
/// command head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateTclNamespaceCall {
    /// The public ensemble command to use instead (e.g. `"dict"`).
    pub public_command: &'static str,
    /// The tail written after the namespace (`create` for
    /// `::tcl::dict::create`, `a::b` for `::tcl::dict::a::b`).
    pub tail: String,
    /// Public ensemble spelling for a recognised subcommand, requiring review.
    /// Source classification alone proves neither the binding nor equivalent
    /// private/public behaviour.
    pub suggestion: Option<String>,
}

/// Classify `cmd_name` — the literal command-head text as written (e.g.
/// `::tcl::dict::create` or `tcl::dict::create`) — as a direct call into one
/// of the 11 private `::tcl::` namespaces, resolving the tail against
/// `registry` for `dialect`.
///
/// Accepts both the fully qualified (`::tcl::…`) and bare (`tcl::…`)
/// spellings. Matches the namespace segment **exactly**, not as a
/// substring, so a near-miss (`::tcl::dictionary::foo`) or a user's own
/// namespace nested under `tcl::` (`::tcl::mycustom::foo`) is never
/// flagged. Public, documented namespaces that also live directly under
/// `tcl::` (`tcl::mathop::+`, `tcl::mathfunc::sin`, `tcl::prefix`) are
/// likewise unaffected, since none of them appear in
/// [`private_tcl_namespaces`].
///
/// Returns `None` when:
/// * the namespace segment has no tail at all (`::tcl::dict` alone) — there
///   is nothing to suggest in its place;
/// * `cmd_name` is itself a registered command for `dialect` that the
///   registry does *not* mark as an ensemble's private backing — it knows
///   `tcl::chan::memchan` as a real tcllib package command, so that is
///   public by construction, whatever namespace it happens to live in,
///   while `::tcl::dict::create`'s standalone spec carries
///   [`crate::spec::CommandSpec::implementation_namespace`] and stays
///   private;
/// * the namespace is [`TailRule::EnsembleSubcommandsOnly`] and the tail is
///   not one of the public ensemble's subcommands.
#[must_use]
pub fn classify_private_tcl_namespace_call(
    cmd_name: &str,
    registry: &crate::CommandRegistry,
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<PrivateTclNamespaceCall> {
    if dialect.is_some_and(|query| {
        query
            .core
            .nearest()
            .is_some_and(|(family, _)| family == tcl_dialect::model::Family::Jim)
    }) {
        return None;
    }
    let mut components = tcl_syntax::naming::qualifier_component_extents(cmd_name.as_bytes());
    let root = components.next()?;
    if &cmd_name[root] != "tcl" {
        return None;
    }
    let namespace = &cmd_name[components.next()?];
    let tail = &cmd_name[components.next()?.start..];
    let entry = private_tcl_namespaces()
        .iter()
        .find(|ns| ns.namespace == namespace)?;
    // A command the registry knows by this exact qualified name is a real,
    // documented command — unless the registry itself marks it as an
    // ensemble's private backing.  `dict`'s standalone `::tcl::dict::*`
    // spellings are registered (so hover and arity work on them) and carry
    // [`crate::spec::CommandSpec::implementation_namespace`]; tcllib's
    // `tcl::chan::memchan` and friends are registered without one.
    if registry
        .get_for_surface(
            &tcl_syntax::naming::canonical_written_command(cmd_name),
            dialect,
        )
        .is_some_and(|spec| spec.implementation_namespace.is_none())
    {
        return None;
    }
    let public_command = entry.namespace;
    let is_ensemble_subcommand = registry
        .get_for_surface(public_command, dialect)
        .and_then(|spec| spec.subcommand(tail))
        .is_some_and(|sub| {
            sub.surface
                .is_none_or(|d| surface_admits(d, dialect.as_ref()))
        });
    if entry.tail_rule == TailRule::EnsembleSubcommandsOnly && !is_ensemble_subcommand {
        return None;
    }
    Some(PrivateTclNamespaceCall {
        public_command,
        tail: tail.to_string(),
        suggestion: is_ensemble_subcommand.then(|| format!("{public_command} {tail}")),
    })
}

/// Literal package-name prefix advice for an original written command.
/// Package names remain data; only command geometry uses the shared written
/// name projection. This establishes no loaded package or callable binding.
#[must_use]
pub fn required_package_namespace_advice_covers(package: &str, command: &str) -> bool {
    if package.is_empty() {
        return false;
    }
    let command = tcl_syntax::naming::canonical_written_command(command);
    // A rooted spelling names the same global-relative path.
    let command = tcl_syntax::naming::unroot_rooted_key(&command).unwrap_or(&command);
    command == package
        || tcl_syntax::naming::authored_namespace_hint_tail(command, package).is_some()
}
