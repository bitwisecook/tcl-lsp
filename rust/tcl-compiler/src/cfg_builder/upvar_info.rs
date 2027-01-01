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

//! Per-proc **frame-effect summary** — which names a procedure injects into
//! the frame of whoever calls it.
//!
//! Tcl procedures routinely write their caller's variables: `upvar` aliases
//! a caller-frame name into a local, and `uplevel` runs a whole script up
//! there.  Neither shows up in the caller's own text, so single-function
//! dataflow sees a read of a variable nothing ever assigned.  This module
//! computes, once per procedure, *what a call to it does to the caller's
//! frame*; [`super::CfgBuilder::apply_upvar_invalidation`] then consults it
//! at every call site — a hash lookup plus work proportional to the bound
//! arguments, with no fixpoint.
//!
//! The type is still named [`UpvarInfo`] because the salsa interning layer
//! (`tcl-lsp-db`) stores it by that path; it covers `uplevel` as well.
//!
//! ## What the summary records
//!
//! **Named caller-frame bindings** — `upvar`, resolvable to a name:
//!
//! * **`literal_targets`** — `upvar 1 caller_name local_name`: the source
//!   name is a literal (no `$` substitution), so we know exactly which
//!   caller-frame variable the local aliases.
//! * **`param_targets`** — `upvar 1 $param local_name`: the source is a
//!   `$<param>` reference where the proc has a parameter named
//!   `<param>`.  Resolved at call-site by substituting the actual
//!   argument value passed for that parameter.
//! * **`args_tail_upvar`** — `upvar 1 args local_name`: the source is the
//!   proc's `args` parameter (the trailing-vararg slot).  Each
//!   call-site arg in the tail position is substituted into the alias.
//!
//! **Named caller-frame writes without an alias** — `uplevel`, whose script
//! runs in the caller's frame rather than binding a local:
//!
//! * **`uplevel_literal_writes`** — `uplevel 1 {set n …}` (a brace-literal
//!   body the lowering already turned into [`Statement::UpFrame`]) and
//!   `uplevel 1 [list ::set n …]`. An unqualified constructed command head
//!   resolves in the selected caller namespace and therefore widens.
//! * **`uplevel_param_writes`** — a caller-side name supplied through a
//!   parameter even when the local alias name is dynamic (`upvar 1 $param
//!   $local`), resolved at the call site exactly like `param_targets`.
//! * **`uplevel_forwarded_calls`** — `uplevel 1 [list ::worker target]`: the
//!   constructed script *calls* another proc, so that proc's own `upvar 1`
//!   reaches one frame further out than a plain call would — into **this**
//!   proc's caller.  Resolved one hop, in
//!   [`super::detect_upvar_procs`], where the module-wide map exists.
//!
//! **Opaque caller-frame effects** — the effect is real but the names are
//! not knowable:
//!
//! * **`has_unresolvable_caller_target`** — `upvar 1 $computed x`.
//! * **`caller_frame_opaque_writes` / `caller_frame_opaque_reads`** —
//!   `uplevel 1 $body`: arbitrary code in the caller's frame.
//!
//! ## Frame targeting is not decoration
//!
//! Only a **`Relative(1)`** level (or an omitted one) touches the direct
//! caller.  Everything else is a different frame and must not be reported
//! as a caller-frame binding — pinned on tclsh 9.0.4 and 8.6.14, identical:
//!
//! | written in the callee | frame written | in this summary |
//! |---|---|---|
//! | `upvar 1 x y` / `upvar x y` | the caller | named binding |
//! | `upvar #0 g l` | the global frame | nothing — [`super::global_write_info`] owns it |
//! | `upvar 0 x y` | the callee's **own** frame | nothing |
//! | `upvar 2 far f` | the caller's caller | widen (see below) |
//! | `upvar $lvl a b` | unknown | widen |
//! | `uplevel 1 $body` | the caller | opaque write **and** read |
//! | `eval $body` | the callee's own frame | nothing — [`crate::dynamic_names`] owns it |
//!
//! A level the summary cannot place at the direct caller is widened to an
//! opaque caller-frame write rather than dropped.  Dropping it would leave
//! a real `upvar 2` write invisible to the grandparent frame that receives
//! it, producing a false `W210`; widening only ever silences one. That is
//! the [documented abstention direction][soundness] for every consumer of
//! this summary.
//!
//! [soundness]: crate::dynamic_names

use std::collections::{BTreeMap, BTreeSet};

use super::global_write_info::BodySubstitutions;

use tcl_registry::frame_effect::{FrameArgLayout, FrameEffectSpec, FrameLevel};
use tcl_registry::{
    ArgRole, CommandRegistry, InvocationArgument, InvocationArguments, InvocationWord,
    StateTransition, StateTransitionDomain, TransitionSubject,
};

use crate::command_binding::{
    ModuleCommandBindings, ResolvedBindingInvocation, ResolvedFrameBody, ResolvedFrameBodySelection,
};
use crate::ir::{CommandTokens, ExecutionNamespace, Script, Statement};
use crate::signature_scan::arity::is_variadic_formal_name;

/// Where a procedure first certainly leaves, or ends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FirstExit {
    /// Past a command that may write to the caller.
    #[default]
    AfterWrites,
    /// Before any: `proc p n {upvar 1 $n v; error no; set v 1}`, or
    /// `proc p n {upvar 1 $n v; info exists v}`.
    BeforeWrites,
}

/// Per-proc summary of every `upvar` declaration in the body.
///
/// `literal_targets` /
/// `param_targets` / `args_tail_upvar` are mutually exclusive — each
/// `(source, local)` pair lands in exactly one bucket.  Maps key on
/// the *local* name (the alias target) so caller-side resolution can
/// look up "which caller-frame name does my local `x` alias?" in a
/// single hash hit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct UpvarInfo {
    /// `local_name -> caller_literal_name` for declarations whose
    /// source word is a plain string (no `$` / `[`).
    pub literal_targets: BTreeMap<String, String>,
    /// `local_name -> param_name` for declarations whose source word
    /// is `$<param>` and `<param>` is a proc parameter.  The
    /// caller-side resolver substitutes the actual argument passed
    /// for `<param>` to produce the caller-frame name.
    pub param_targets: BTreeMap<String, String>,
    /// Formals that supply a list of caller names written by an entry loop.
    pub caller_name_lists: BTreeSet<String>,
    /// `local_name`s whose source is `$args` (the trailing-vararg
    /// param).  Each call-site arg in the tail position is aliased
    /// to one of these locals; the per-local pairing is positional,
    /// the order here matches the order of declarations in the
    /// proc body.
    pub args_tail_upvar: Vec<String>,
    /// The proc has an `upvar` whose CALLER-side name cannot be resolved
    /// statically (`upvar 1 $computed x`, or `$foo` where `foo` is not a
    /// parameter): the callee can write *any* caller variable, so
    /// [`Self::caller_side_defs`] under-approximates and the call site must
    /// widen to an opaque caller-frame clobber instead of trusting it.
    pub has_unresolvable_caller_target: bool,
    /// Where the body first leaves at a command that never completes.
    /// The effects are still summarised, since the command may be rebound;
    /// only the read-before-set verdict asks.
    pub first_exit: FirstExit,
    /// Literal caller-frame names the proc may write with **no nameable
    /// local alias** to key on: an `uplevel` script that runs in the
    /// caller's frame (`uplevel 1 {set n 1}`, `uplevel 1 [list ::set n 1]`),
    /// and an `upvar` pair whose *local* side is dynamic (`upvar 1 n $dst`
    /// — the alias still targets exactly the caller's `n`, whatever local
    /// name it lands under).
    pub uplevel_literal_writes: BTreeSet<String>,
    /// Parameter names whose **value** names a caller-frame variable the
    /// proc may write without a nameable local alias — `upvar 1 $varName
    /// $dst` with a dynamic local side. Resolved at the call
    /// site against the actual argument passed for that parameter, exactly
    /// like [`Self::param_targets`].
    pub uplevel_param_writes: BTreeSet<String>,
    /// `uplevel <caller frame> [list CMD ARG…]` sites whose source-proven
    /// literal `CMD` is not a registry command — a candidate user proc whose
    /// own caller-frame
    /// effects land in *this* proc's caller.  Stored unresolved because a
    /// per-proc walk cannot see the module; [`super::detect_upvar_procs`]
    /// resolves each entry one hop against the completed map.
    ///
    /// Each entry is `(command, constructed argument words)`.
    pub uplevel_forwarded_calls: Vec<(String, Vec<String>)>,
    /// The proc runs a script it cannot read in its caller's frame
    /// (`uplevel 1 $body`), or aliases a caller-frame name it cannot place
    /// (`upvar 2 …`, `upvar $lvl …`).  **Any** caller-frame name may be
    /// created or overwritten, so a call site must widen instead of
    /// enumerating.
    pub caller_frame_opaque_writes: bool,
    /// The proc runs a script in its caller's frame that, as far as the code
    /// the module holds decides, spells every caller-frame name it writes
    /// ([`Self::uplevel_literal_writes`]): `uplevel 1 [list set from 1]`,
    /// `uplevel 1 {incr n}`. Its relative command heads resolve in a
    /// namespace only the run time selects, and each is the registry's
    /// command wherever the module's command table can tell
    /// ([`ModuleCommandBindings::relative_head_is_the_registry_command`]); a
    /// constructed body's constructor may be one only a module-wide effect
    /// nothing can bound replaces. Only code the module cannot see could make
    /// the script write another name.
    ///
    /// Every rewrite reads it as [`Self::caller_frame_opaque_writes`]
    /// ([`Self::caller_frame_barrier`]); a diagnostic, which takes unseen code
    /// not to reach the frame, reads only the names the script spells
    /// ([`Self::caller_frame_unspelled_writes`]).
    pub caller_frame_spelled_writes: SpelledCallerWrites,
    /// The same script may **read** any caller-frame name, so no store in
    /// the caller can be proved dead across the call.
    pub caller_frame_opaque_reads: bool,
    /// It runs a command whose name is computed (`$c 1 {…}`), here or in a
    /// procedure it calls. The command may be `uplevel` or `upvar`, so it may
    /// read, write or unset any variable of any frame below. A rewrite must
    /// assume that; a diagnostic does not.
    pub computed_command: ComputedCommand,
    /// Caller-side source words of alias pairs whose **local** side is
    /// dynamic (`upvar 1 x $dst` records `x`), as written — so a
    /// wholly-dynamic pair records its source word verbatim.
    ///
    /// Deliberately *not* part of [`Self::is_empty`]'s summary contract, and
    /// no caller-side resolver reads it: it exists for the strictly
    /// structural question [`reaches_caller_frame`] asks — "can this body
    /// reach its caller's frame at all?" — where an alias nobody can name
    /// counts every bit as much as a nameable one.  The *caller-side effect*
    /// of such a pair is carried separately: a literal source
    /// goes into [`Self::uplevel_literal_writes`], a `$param` source into
    /// [`Self::uplevel_param_writes`], and anything else widens through
    /// [`Self::has_unresolvable_caller_target`] — all of which `is_empty`
    /// covers, so `detect_upvar_procs` registers the proc and its call
    /// sites widen.
    pub unnameable_local_aliases: BTreeSet<String>,
    /// How far out of this proc's own frame its frame effects reach — see
    /// [`FrameReach`].
    ///
    /// Not part of [`Self::is_empty`]'s summary contract on its own: every
    /// site that sets it past the caller also sets
    /// [`Self::caller_frame_opaque_writes`], which `is_empty` already covers.
    pub frame_reach: FrameReach,
    /// Frame selections that may be carried through an ordinary call.
    pub beyond_caller: BTreeSet<FrameLevel>,
    /// Binding-resolved terminal user procedures this proc invokes as
    /// **ordinary** calls (not through `uplevel`), deduplicated.
    ///
    /// [`super::detect_upvar_procs`] uses these edges to carry selections
    /// that land beyond the callee's caller. Like [`Self::unnameable_local_aliases`] it is
    /// structural bookkeeping, not a caller-side effect, so it stays out of
    /// [`Self::is_empty`].
    pub plain_calls: BTreeSet<String>,
    /// The user procedures run by a script in another frame, the caller's or
    /// one past it (`uplevel 1 {helper}`). A selection of theirs starts from
    /// that frame, so a call carries it further than a plain one does.
    /// Bookkeeping, like [`Self::plain_calls`].
    pub selected_frame_calls: BTreeSet<String>,
    /// Each parameter whose value names a caller-frame variable
    /// ([`Self::param_targets`], [`Self::uplevel_param_writes`]) that has a
    /// default: the name a call omitting it binds it to, as Tcl decodes the
    /// default, or `None` where the parameter list cannot be read. A
    /// parameter with no default has no entry: a call omitting it raises.
    pub param_defaults: BTreeMap<String, Option<String>>,
    /// The jumps of the loop around a call the call may make (`return -code
    /// break`).
    pub loop_jumps: super::jumps::LoopJumps,
    /// The parameters it runs as a script, whose `return -code break` is the
    /// call's own completion.
    pub jump_scripts: super::jumps::ScriptParams,
    /// The procedures this one leaves for by `tailcall`. Structural
    /// bookkeeping, as [`Self::plain_calls`] is.
    pub tail_calls: BTreeSet<String>,
    /// The jumps it makes further out than its own call (`return -level 2
    /// -code break`), until they are given to its callers.
    pub outer_jumps: super::jumps::LoopJumps,
    /// Parameters whose value the proc runs as a script in its own frame
    /// (`proc run {s} {eval $s}`). A script passed for one reaches its caller
    /// one level up, as the body of a lambda applied there does.
    pub script_params: BTreeSet<String>,
    /// Its one parameter, where all it does is run that as a script in its
    /// caller's frame (`proc run {s} {uplevel 1 $s}`).
    pub passthrough_param: Option<String>,
}

/// Whether a procedure runs a command whose name is computed
/// ([`UpvarInfo::computed_command`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComputedCommand {
    /// It runs none.
    #[default]
    None,
    /// It evaluates an expression whose text only its arguments give (`expr
    /// $c`), which runs a command where one of them holds more than plain text.
    InArguments,
    /// It evaluates an expression whose text nothing shows (`if $c`), which
    /// may run a command, or applies a lambda whose text nothing shows (`apply
    /// $::f`), which may reach any frame below. Only a rewrite counts that:
    /// such text holds code, and such a lambda links a caller, in few programs.
    InText,
    /// Only a script it hands to a procedure that runs it in this one's frame
    /// is computed (`run $s` with `proc run s {uplevel 1 $s}`). A rewrite
    /// counts that as [`Self::Runs`].
    Handed,
    /// It runs one.
    Runs,
}

/// Whether a procedure runs, in its caller's frame, a script whose spelled
/// names are all it writes only as far as the code the module holds decides
/// ([`UpvarInfo::caller_frame_spelled_writes`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SpelledCallerWrites {
    /// It runs none.
    #[default]
    None,
    /// It runs one: code the module cannot see that shadows a command the
    /// script runs could make it write another name.
    UnlessShadowed,
}

/// What a call omitting a parameter whose value names a caller-frame
/// variable binds the parameter to ([`UpvarInfo::default_name`]).
pub(super) enum OmittedName<'a> {
    /// Nothing: the parameter has no default, and the call raises.
    Raises,
    /// The caller-frame variable its default names.
    Names(&'a str),
    /// A default that names no variable the analysis can place — an
    /// element, a name with a substitution character — or a parameter
    /// list that cannot be read.
    Unplaceable,
}

#[derive(Debug, Default)]
pub(super) struct CallerSideEffects {
    pub defs: Vec<String>,
    pub opaque: bool,
}

fn push_caller_side_def(effects: &mut CallerSideEffects, name: &str) {
    let name = crate::naming::normalise_var_name(name);
    if !name.is_empty() && !effects.defs.iter().any(|found| found == name) {
        effects.defs.push(name.to_owned());
    }
}

fn project_caller_name_list(
    effects: &mut CallerSideEffects,
    literal: Option<&str>,
    escapes: tcl_dialect::EscapeSyntax,
) {
    let Some(names) =
        literal.and_then(|value| tcl_syntax::list::split_list_in(value, escapes).ok())
    else {
        effects.opaque = true;
        return;
    };
    for name in names {
        if is_var_name(&name) && !name.contains(':') {
            push_caller_side_def(effects, &name);
        } else {
            effects.opaque = true;
        }
    }
}

/// How far out of a procedure's own frame its `upvar` / `uplevel` effects
/// reach, as far as the summary can tell.
///
/// A **level-1** effect (`upvar 1`, `uplevel 1`) writes the direct caller's
/// frame and stops there: it is emphatically not transitive through an
/// ordinary call, because the callee's caller *is* the wrapper
/// (`detect_upvar_procs_does_not_propagate_through_a_plain_call_wrapper`
/// pins the tclsh transcript). A level that lands **past** the direct caller
/// is carried in [`UpvarInfo::beyond_caller`]. Each ordinary call reduces
/// a relative distance by one, so the caller receives the effect when it
/// reaches that frame.
///
/// On tclsh 9.0.4 and 8.6.16, identically: with
/// `proc setUp2 {var} {uplevel 2 [list set $var 99]}`,
/// `proc middle {} {setUp2 answer}` and
/// `proc outer {} {middle; return $answer}`, `outer` returns `99` — `answer`
/// is genuinely set in `outer`'s frame by a proc `outer` never calls
/// directly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FrameReach {
    /// Nothing lands further out than the direct caller, so the summary's
    /// other fields describe the whole effect.
    #[default]
    NoFurtherThanTheCaller,
    /// At least one effect lands past the direct caller — an `upvar 2` /
    /// `uplevel 2` / `uplevel #3`, or a level word nothing static can place
    /// (`uplevel [expr {[info level] - $n}] …`).
    PastTheCaller,
}

impl UpvarInfo {
    /// Whether it runs a command whose name is computed.
    #[must_use]
    pub fn runs_computed_command(&self) -> bool {
        self.computed_command != ComputedCommand::None
    }

    /// Record that it runs one, where `found`.
    pub(super) const fn note_computed_command(&mut self, found: bool) {
        if found {
            self.computed_command = ComputedCommand::Runs;
        }
    }

    /// Record what a procedure it calls runs.
    pub(super) fn note_called_command(&mut self, called: ComputedCommand) {
        self.computed_command = self.computed_command.max(called);
    }

    /// True if every bucket is empty — no `upvar` declarations in
    /// the proc body.  Callers with no upvar info can skip the
    /// per-call resolution path.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.literal_targets.is_empty()
            && self.param_targets.is_empty()
            && self.caller_name_lists.is_empty()
            && self.args_tail_upvar.is_empty()
            && self.uplevel_literal_writes.is_empty()
            && self.uplevel_param_writes.is_empty()
            && self.uplevel_forwarded_calls.is_empty()
            && self.script_params.is_empty()
            // A flag-only summary still matters: an unresolvable caller
            // target means call sites must widen, so the info must not be
            // dropped by `detect_upvar_procs`'s emptiness filter.
            && !self.has_unresolvable_caller_target
            && !self.caller_frame_opaque_writes
            && self.caller_frame_spelled_writes == SpelledCallerWrites::None
            && !self.caller_frame_opaque_reads
            && !self.loop_jumps.any()
            && self.jump_scripts.is_empty()
            && !self.runs_computed_command()
    }

    /// Whether an effect of the body reaches its caller, a computed command
    /// aside, which may be anything.
    pub(super) fn reaches_caller(&self) -> bool {
        let spelled = Self {
            computed_command: ComputedCommand::None,
            ..self.clone()
        };
        !spelled.is_empty()
    }

    /// The caller-frame barrier a call to this proc imposes on the calling
    /// function: `writes` when any name in the caller's frame may be
    /// created or overwritten under a name this analysis cannot enumerate,
    /// `reads` when any store in the caller may be observed.
    ///
    /// `destroys` rides with `reads`: only an arbitrary script
    /// (`uplevel 1 $body`) can `unset` a caller-frame name, and that is
    /// exactly the case that sets `reads` too.  An unresolvable `upvar`
    /// target writes through an alias, which cannot destroy the binding.
    #[must_use]
    pub fn caller_frame_barrier(&self) -> crate::dynamic_names::DynamicNameBarrier {
        crate::dynamic_names::DynamicNameBarrier {
            writes: self.caller_frame_unspelled_writes()
                || self.caller_frame_spelled_writes == SpelledCallerWrites::UnlessShadowed,
            // A link to a caller name the summary cannot place reads and
            // unsets it as freely as it writes it: `upvar 1 $v x; return $x`.
            destroys: self.caller_frame_opaque_reads || self.has_unresolvable_caller_target,
            reads: self.caller_frame_opaque_reads || self.has_unresolvable_caller_target,
        }
    }

    /// Whether a call to this proc may write a caller-frame name its summary
    /// does not spell, even taking code the module cannot see not to reach
    /// the caller: [`Self::caller_frame_barrier`]'s `writes` less
    /// [`Self::caller_frame_spelled_writes`].
    #[must_use]
    pub const fn caller_frame_unspelled_writes(&self) -> bool {
        self.caller_frame_opaque_writes || self.has_unresolvable_caller_target
    }

    /// What a call omitting `param` binds it to ([`OmittedName`]).
    pub(super) fn default_name(&self, param: &str) -> OmittedName<'_> {
        match self.param_defaults.get(param) {
            None => OmittedName::Raises,
            Some(Some(name)) if is_var_name(name) => OmittedName::Names(name),
            Some(_) => OmittedName::Unplaceable,
        }
    }

    /// Resolve the caller-frame name aliased by *local* in this
    /// proc.  Returns the literal name for `literal_targets`, the
    /// substituted argument value for `param_targets` (looked up in
    /// the supplied `args` map), and `None` when *local* isn't an
    /// upvar target or when the param substitution fails.
    ///
    /// `args` maps proc parameter names to the literal value passed
    /// at the call site (or `None` when the value is dynamic).
    /// `args_tail_upvar` resolution is positional and lives outside
    /// this helper — caller-side logic walks the per-local list and
    /// pairs each entry with the corresponding tail-position
    /// argument.
    #[must_use]
    pub fn resolve_literal_or_param(
        &self,
        local: &str,
        args: &BTreeMap<String, Option<String>>,
    ) -> Option<String> {
        if let Some(lit) = self.literal_targets.get(local) {
            return Some(lit.clone());
        }
        if let Some(param) = self.param_targets.get(local) {
            return args.get(param).and_then(Clone::clone);
        }
        None
    }

    /// Resolve every upvar declaration in this proc against a call
    /// site, returning the unique set of caller-frame variable names
    /// the proc may modify via its upvars.
    ///
    /// `call_args` is the positional argument list at the call site;
    /// `params` is the callee proc's parameter list (used to locate
    /// param-based upvar sources by positional index).  Resolution:
    ///
    /// * Every value in [`literal_targets`](Self::literal_targets) is
    ///   added directly — those are caller-frame literal names.
    /// * For each value in [`param_targets`](Self::param_targets), we
    ///   find the param's positional index in `params`, look up the
    ///   actual argument value at that index in `call_args` — the name
    ///   the parameter's default spells where the call omits it
    ///   ([`Self::param_defaults`]) — and normalise it (stripping `$` /
    ///   `${…}` / `(…)` suffixes).
    /// * For each entry in [`args_tail_upvar`](Self::args_tail_upvar),
    ///   we pair it positionally with a tail argument at the call
    ///   site (tail start = `params.len() - 1`, since `args` consumes
    ///   the trailing slot in the param list).
    ///
    /// This profile-free entry point accepts literal Tcl values and uses the
    /// unversioned list escape rules. Source-aware calls use their profile's
    /// escape rules in the structured projection.
    #[must_use]
    pub fn caller_side_defs(&self, call_args: &[String], params: &[String]) -> Vec<String> {
        let words: Vec<_> = call_args.iter().map(String::as_str).collect();
        self.caller_side_effects(
            InvocationArguments::literals(&words),
            params,
            tcl_dialect::EscapeSyntax::default(),
        )
        .defs
    }

    /// Resolve caller-frame targets without treating substituted source text
    /// as the value Tcl passes. Expansion makes its position and the suffix
    /// after it opaque, while preserving any exactly-mapped argv prefix.
    #[must_use]
    pub(super) fn caller_side_effects(
        &self,
        call_args: InvocationArguments<'_>,
        params: &[String],
        escapes: tcl_dialect::EscapeSyntax,
    ) -> CallerSideEffects {
        let mut effects = CallerSideEffects::default();
        for name in self
            .literal_targets
            .values()
            .chain(self.uplevel_literal_writes.iter())
        {
            push_caller_side_def(&mut effects, name);
        }
        for param_name in self
            .param_targets
            .values()
            .chain(self.uplevel_param_writes.iter())
        {
            if let Some(index) = params.iter().position(|param| param == param_name) {
                match call_args.argv_at(index) {
                    InvocationArgument::Word(InvocationWord::Literal(name)) => {
                        push_caller_side_def(&mut effects, name);
                    }
                    InvocationArgument::Word(_) | InvocationArgument::Indeterminate => {
                        effects.opaque = true;
                    }
                    InvocationArgument::Missing => match self.default_name(param_name) {
                        OmittedName::Names(name) => push_caller_side_def(&mut effects, name),
                        OmittedName::Unplaceable => effects.opaque = true,
                        OmittedName::Raises => {}
                    },
                }
            }
        }
        if !self.caller_name_lists.is_empty() {
            if call_args.exact_argv_len() == Some(params.len()) {
                for param in &self.caller_name_lists {
                    if let Some(index) = params.iter().position(|name| name == param) {
                        project_caller_name_list(
                            &mut effects,
                            call_args.literal_at(index),
                            escapes,
                        );
                    }
                }
            } else {
                effects.opaque = true;
            }
        }
        if !self.args_tail_upvar.is_empty() {
            let tail_start = params.len().saturating_sub(1);
            for (index, _) in self.args_tail_upvar.iter().enumerate() {
                match call_args.argv_at(tail_start + index) {
                    InvocationArgument::Word(InvocationWord::Literal(name)) => {
                        push_caller_side_def(&mut effects, name);
                    }
                    InvocationArgument::Word(_) | InvocationArgument::Indeterminate => {
                        effects.opaque = true;
                    }
                    InvocationArgument::Missing => {}
                }
            }
        }
        effects
    }
}

/// True if *src* is exactly one `$<param>` or `${<param>}` reference,
/// returning the inner param name.  The IR lowerer normalises bare
/// `$name` to `${name}` for some shapes, so we accept both.
fn is_dollar_param_ref(raw_src: &str, config: tcl_lexer::LexerConfig) -> Option<&str> {
    let extent = tcl_lexer::whole_var_ref(raw_src, config).filter(|e| e.index.is_none())?;
    let inner = extent.name_in(raw_src);
    is_var_name(inner).then_some(inner)
}

/// True if *name* is a plain literal name with no substitutions or
/// special characters.
fn is_literal_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('$')
        && !name.contains('[')
        && !name.contains('{')
        && !name.contains('"')
        && !name.contains(' ')
}

fn is_var_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
}

/// Resolve a frame-crossing command's level word and its remaining
/// arguments through the registry's [`FrameEffectSpec`].
fn resolve_frame_args<'a>(
    spec: FrameEffectSpec,
    args: &'a [String],
    registry: &tcl_registry::CommandRegistry,
) -> (FrameLevel, &'a [String]) {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let taken = spec.level_word_len(&refs);
    let level = if taken == 0 {
        FrameLevel::DEFAULT
    } else {
        FrameLevel::parse_in(&args[0], registry).unwrap_or(FrameLevel::Dynamic)
    };
    (level, &args[taken..])
}

/// Whether `body` can reach the **caller's** frame — through an `upvar`
/// alias (whatever the dynamism of either side of the pair), an `uplevel`
/// script that runs there, or a level this analysis cannot place.
///
/// The strictly structural counterpart to [`collect_upvar_targets`], which
/// answers the richer question "*which* caller-frame names, through which
/// local?".  Every alias pair contributes to a bucket
/// [`UpvarInfo::is_empty`] covers — a dynamic **source** lands in
/// `param_targets` or sets `has_unresolvable_caller_target`, and a dynamic
/// **local** (`upvar 1 x $dst`) files its caller-side name in the keyless
/// write buckets (or widens).  [`UpvarInfo::unnameable_local_aliases`] is
/// kept as the purely structural record of the dynamic-local pairs.
///
/// A dynamic name makes an alias *more* dangerous, never exempt, so this
/// deliberately reads the whole summary rather than any one bucket.
///
/// Consumed by the optimiser's `TclOO` method-body propagation gate, which
/// must decide whether a *sibling* body's private locals can survive a `my` /
/// `next` dispatch to this one — a call the CFG's upvar-callee table cannot
/// model, because the dispatch never names its target.
#[must_use]
pub fn reaches_caller_frame(body: &Script, params: &[String]) -> CallerFrameReach {
    let mut info = collect_upvar_targets(body, params);
    let computed_command = std::mem::take(&mut info.computed_command);
    if !info.is_empty() || !info.unnameable_local_aliases.is_empty() {
        CallerFrameReach::Reaches
    } else if computed_command != ComputedCommand::None {
        CallerFrameReach::MayReach
    } else {
        CallerFrameReach::None
    }
}

/// Whether a body, or what a method's dispatch may run, reaches the frame of
/// its caller.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CallerFrameReach {
    /// It does not.
    #[default]
    None,
    /// It runs a computed command, which may be `uplevel` or `upvar`
    /// ([`UpvarInfo::runs_computed_command`]).
    MayReach,
    /// It aliases, reads or writes that frame.
    Reaches,
}

/// Collect the per-proc frame-effect summary from a proc body.
///
/// `params` is the proc's parameter list (used to gate
/// `param_targets`).  `body` is the lowered IR body.  Walks every
/// statement for a registry-declared frame-crossing command
/// ([`FrameEffectSpec`]) and accumulates the result in [`UpvarInfo`].
#[must_use]
pub fn collect_upvar_targets(body: &Script, params: &[String]) -> UpvarInfo {
    collect_upvar_targets_with_registry(body, params, tcl_registry::default_registry())
}

/// Collect a per-procedure frame-effect summary against the exact command
/// registry that lowered `body`.
///
/// The default wrapper remains useful for standalone structural callers, but
/// whole-module CFG construction uses this entry point so a custom command's
/// registry-declared frame grammar is neither lost nor replaced by Tcl 8.6
/// defaults.
#[must_use]
pub fn collect_upvar_targets_with_registry(
    body: &Script,
    params: &[String],
    registry: &CommandRegistry,
) -> UpvarInfo {
    let mut substitutions = BodySubstitutions::new(registry);
    collect_upvar_targets_inner(
        body,
        params,
        registry,
        None,
        "::",
        &mut substitutions,
        false,
    )
}

/// Whole-module counterpart which can prove the live binding of a
/// source-level list constructor before trusting its result as script words.
pub(super) fn collect_upvar_targets_with_bindings(
    body: &Script,
    params: &[String],
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    substitutions: &mut BodySubstitutions<'_>,
    alias_trace: bool,
) -> UpvarInfo {
    collect_upvar_targets_inner(
        body,
        params,
        registry,
        Some(bindings),
        namespace,
        substitutions,
        alias_trace,
    )
}

/// Whether `procedure` is [`FirstExit::BeforeWrites`], whose statement `leaves` where
/// it never completes normally.
pub(super) fn leaves_before_writing(
    procedure: &crate::ir::Procedure,
    registry: &CommandRegistry,
    leaves: impl Fn(&Statement) -> bool,
) -> bool {
    use tcl_registry::Traits;
    let statements = &procedure.body.statements;
    let at = statements.iter().position(leaves);
    let at = at.unwrap_or(statements.len());
    let traits = |command: &str| registry.get(command).map(|spec| spec.traits);
    let runs_no_script = |command: &str| {
        traits(command).is_some_and(|traits| !traits.contains(Traits::CREATES_BARRIER))
    };
    let mut aliases: Vec<&String> = Vec::new();
    let mut writers = Script::default();
    for statement in &statements[..at] {
        match statement {
            Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } => {
                if traits(command)
                    .is_some_and(|traits| traits.contains(Traits::CREATES_SCOPE_ALIAS))
                {
                    aliases.extend(args);
                } else if runs_no_script(command) {
                    writers.statements.push(statement.clone());
                } else {
                    return false;
                }
            }
            Statement::AssignConst { .. }
            | Statement::AssignExpr { .. }
            | Statement::AssignValue { .. }
            | Statement::Incr { .. } => writers.statements.push(statement.clone()),
            _ => return false,
        }
        let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
        let known = |words: &Vec<_>| {
            words
                .first()
                .is_some_and(|head: &crate::ir_helpers::CommandWord| {
                    !head.substituted && !head.expanded && runs_no_script(&head.text)
                })
        };
        if embedded.opaque || !embedded.all_commands().all(known) {
            return false;
        }
    }
    let mut written = BTreeSet::new();
    crate::ssa::nested_writes(&writers, registry, &mut written);
    written.iter().all(|name| {
        let base = crate::naming::split_element_ref(name).map_or(name.as_str(), |(base, _)| base);
        !base.contains(['$', '[', ':']) && !aliases.iter().any(|alias| *alias == base)
    })
}

fn collect_upvar_targets_inner(
    body: &Script,
    params: &[String],
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    substitutions: &mut BodySubstitutions<'_>,
    alias_trace: bool,
) -> UpvarInfo {
    let mut info = UpvarInfo::default();
    let mut statements = body.statements.as_slice();
    if !alias_trace
        && let Some(bindings) = bindings
        && let Some((first, rest)) = statements.split_first()
        && let Some(formal) = caller_list_formal(first, params, registry, bindings, namespace)
    {
        info.caller_name_lists.insert(formal.to_owned());
        statements = rest;
    }
    walk_script(
        statements,
        params,
        registry,
        bindings,
        namespace,
        &mut info,
        substitutions,
    );
    info
}

/// A caller-name list read before the procedure has changed any formals.
fn caller_list_formal<'a>(
    statement: &'a Statement,
    params: &[String],
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
) -> Option<&'a str> {
    use crate::ir::{Provenance, WordExpr};
    use tcl_registry::hooks::LoweringHookId;

    let Statement::Foreach {
        iterators,
        body,
        raw_tokens: Some(tokens),
        ..
    } = statement
    else {
        return None;
    };
    let [iterator] = iterators.as_slice() else {
        return None;
    };
    let [item] = iterator.vars.as_slice() else {
        return None;
    };
    if params.contains(item)
        || !is_var_name(item)
        || item.contains(':')
        || is_variadic_formal_name(item)
    {
        return None;
    }
    let [
        _,
        vars,
        WordExpr::Variable { source, .. },
        WordExpr::BracedLiteral { .. },
    ] = tokens.words()
    else {
        return None;
    };
    crate::registry_invocation::invocation_word(vars).literal()?;
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let formal = is_dollar_param_ref(&iterator.list_arg, config)?;
    if source.provenance != Provenance::Source
        || is_variadic_formal_name(formal)
        || !params.iter().any(|name| name == formal)
    {
        return None;
    }
    if trusted_lowering_hook(tokens, registry, bindings, namespace) != Some(LoweringHookId::Foreach)
    {
        return None;
    }
    let [
        alias @ Statement::Call {
            tokens: Some(alias_tokens),
            ..
        },
        write,
    ] = body.statements.as_slice()
    else {
        return None;
    };
    trusted_command(alias_tokens, registry, bindings, namespace)?;
    if alias_tokens
        .words()
        .iter()
        .any(|word| matches!(word, WordExpr::Expand { .. } | WordExpr::Opaque { .. }))
    {
        return None;
    }
    let local = caller_list_write(write, params, registry, bindings, namespace, config)?;
    if local == item || params.iter().any(|name| name == local) {
        return None;
    }
    let resolved = bindings.resolve_statement(alias, registry, namespace);
    let [invocation] = resolved.as_slice() else {
        return None;
    };
    let transitions = invocation.facts.state_transitions.declared()?;
    if transitions
        .facts()
        .iter()
        .filter(|fact| matches!(fact.transition, StateTransition::VariableCellAlias(_)))
        .count()
        != 1
    {
        return None;
    }
    let mut observed = UpvarInfo::default();
    record_upvar_call(
        Some(transitions),
        &invocation.arguments,
        std::slice::from_ref(item),
        &mut observed,
        registry,
    );
    let links = std::mem::take(&mut observed.param_targets);
    (observed.is_empty()
        && observed.unnameable_local_aliases.is_empty()
        && links.len() == 1
        && links.get(local) == Some(item))
    .then_some(formal)
}

fn trusted_command(
    tokens: &CommandTokens,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
) -> Option<String> {
    let head = crate::registry_invocation::invocation_word(tokens.words().first()?).literal()?;
    trusted_head(head, registry, bindings, namespace)
}

/// The builtin the literal `head` reaches in `namespace`.
fn trusted_head(
    head: &str,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
) -> Option<String> {
    let crate::realm::HeadVerdict::Builtin(target) = bindings.resolve_head(
        crate::realm::HeadSpelling::Literal(head),
        &ExecutionNamespace::exact(namespace),
        registry,
    ) else {
        return None;
    };
    Some(target)
}

fn trusted_lowering_hook(
    tokens: &CommandTokens,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
) -> Option<tcl_registry::hooks::LoweringHookId> {
    let target = trusted_command(tokens, registry, bindings, namespace)?;
    registry.get(&target)?.lowering_hook
}

/// The loop writes through the link without evaluating any other commands.
fn caller_list_write<'a>(
    write: &'a Statement,
    params: &[String],
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<&'a str> {
    let (name, hook) = match write {
        Statement::AssignValue {
            name,
            value,
            tokens: Some(tokens),
            ..
        } => {
            let value = is_dollar_param_ref(value, config)?;
            if !params.iter().any(|formal| formal == value) {
                return None;
            }
            (
                name,
                trusted_lowering_hook(tokens, registry, bindings, namespace),
            )
        }
        Statement::AssignConst { name, .. } => (
            name,
            trusted_head("set", registry, bindings, namespace)
                .and_then(|target| registry.get(&target)?.lowering_hook),
        ),
        _ => return None,
    };
    (is_var_name(name)
        && !name.contains(':')
        && hook == Some(tcl_registry::hooks::LoweringHookId::Set))
    .then_some(name)
}

fn walk_script(
    stmts: &[Statement],
    params: &[String],
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
    substitutions: &mut BodySubstitutions<'_>,
) {
    for stmt in stmts {
        walk_stmt(
            stmt,
            params,
            registry,
            bindings,
            namespace,
            info,
            substitutions,
        );
    }
}

/// Whether the name of the command `stmt` runs is computed.
fn head_is_computed(stmt: &Statement) -> bool {
    let (Statement::Call {
        command, tokens, ..
    }
    | Statement::Barrier {
        command, tokens, ..
    }) = stmt
    else {
        return false;
    };
    tokens.as_ref().and_then(|t| t.words().first()).map_or_else(
        || command.contains(['$', '[']),
        |head| {
            crate::registry_invocation::invocation_word(head)
                .literal()
                .is_none()
        },
    )
}

/// Whether `body` runs a command whose name is computed, at any depth.
fn body_runs_computed_command(body: &Script, registry: &CommandRegistry) -> bool {
    let mut found = false;
    crate::ir::for_each_statement(body, &mut |stmt| {
        found = found
            || head_is_computed(stmt)
            || crate::ir_helpers::evaluated_command_substitutions(stmt, registry)
                .all_commands()
                .any(|words| words.first().is_some_and(|head| head.literal().is_none()));
    });
    found
}

/// Whether `command` replaces the frame it runs in (`tailcall`).
fn replaces_frame(registry: &CommandRegistry, command: &str) -> bool {
    registry
        .invocation_traits(command, &[], registry.own_surface_query())
        .contains(tcl_registry::Traits::REPLACES_FRAME)
}

/// The replacement command executes in the caller's frame. Its frame
/// selections can read, write or link cells in any ancestor of that frame.
fn widen_for_frame_replacement(info: &mut UpvarInfo) {
    widen_beyond_caller(info, FrameLevel::Dynamic);
    info.caller_frame_opaque_reads = true;
}

#[allow(clippy::too_many_lines)] // One exhaustive IR walk keeps frame-context transitions coupled.
fn walk_stmt(
    stmt: &Statement,
    params: &[String],
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
    substitutions: &mut BodySubstitutions<'_>,
) {
    info.note_computed_command(head_is_computed(stmt));
    record_embedded_frame_effects(
        substitutions.get(stmt),
        stmt.span(),
        params,
        registry,
        bindings,
        namespace,
        info,
    );
    match stmt {
        Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } => {
            if let Some(bindings) = bindings {
                // Ordinary-call composition needs the effective retained user
                // procedure, not the source spelling. An alias, namespace
                // fallback, or user-defined unknown handler can all select a
                // different terminal procedure while adding argv of their own.
                bindings.for_each_resolved_invocation(stmt, namespace, |target, _| {
                    if !target.registry_backed {
                        record_plain_call(&target.command, info);
                    }
                });
                // The source spelling may be an alias of `upvar`/`uplevel`.
                // Resolve its terminal registry descriptors and their
                // alias-prepended argv before interpreting the frame grammar;
                // consulting the source head would drop a leading frame level
                // or miss the effect entirely.
                for invocation in bindings.resolve_statement(stmt, registry, namespace) {
                    if replaces_frame(registry, &invocation.facts.canonical_command) {
                        widen_for_frame_replacement(info);
                    }
                    let Some(spec) = invocation.facts.frame_effect else {
                        continue;
                    };
                    match spec.layout {
                        FrameArgLayout::AliasPairs => record_upvar_call(
                            invocation.facts.state_transitions.declared(),
                            &invocation.arguments,
                            params,
                            info,
                            registry,
                        ),
                        FrameArgLayout::OpaqueCallerVars => {}
                        FrameArgLayout::ScriptInCurrentFrame
                        | FrameArgLayout::ScriptInSelectedFrame => {
                            record_resolved_frame_body(
                                &invocation,
                                FrameLevel::Relative(0),
                                params,
                                registry,
                                bindings,
                                namespace,
                                &ExecutionNamespace::exact(namespace),
                                info,
                                0,
                            );
                        }
                    }
                }
                // A closed may-binding still has an unknown alternative when
                // it cannot enumerate the invoked implementation. That
                // implementation may select any registry-declared frame
                // effect (or arbitrary caller-frame Tcl), so preserve the
                // known alternatives above and widen for the unknown one.
                if bindings.target_resolution_may_be_unknown(command, namespace) {
                    info.caller_frame_opaque_writes = true;
                    info.caller_frame_opaque_reads = true;
                }
                return;
            }
            if replaces_frame(registry, command) {
                widen_for_frame_replacement(info);
            }
            match registry.frame_effect(command) {
                Some(spec) if spec.layout == FrameArgLayout::AliasPairs => {
                    let facts = crate::var_escape::helpers::invocation_facts(stmt, registry);
                    record_upvar_call(
                        facts
                            .as_ref()
                            .and_then(|facts| facts.state_transitions.declared()),
                        args,
                        params,
                        info,
                        registry,
                    );
                }
                Some(spec) if spec.layout == FrameArgLayout::ScriptInSelectedFrame => {
                    record_uplevel_call(spec, args, registry, None, namespace, info);
                }
                Some(_) => {}
                None => record_plain_call(command, info),
            }
        }
        // `uplevel <level> {literal body}` — the lowering already proved the
        // body readable and inlined it here. Its writes land in the frame
        // `frame_shift`/`absolute` select, so only the caller-frame form
        // contributes directly; `#0` / `0` miss the caller entirely, and a
        // deeper level carries its selected frame into the procedure
        // composition pass.
        Statement::UpFrame {
            frame_shift,
            absolute,
            body,
            tokens,
            ..
        } => match (*absolute, *frame_shift) {
            (false, 1) => {
                info.note_computed_command(body_runs_computed_command(body, registry));
                record_upframe_body(
                    body,
                    upframe_body_is_braced(tokens.as_ref()),
                    registry,
                    bindings,
                    namespace,
                    info,
                );
            }
            // `uplevel 0` preserves the callee frame. Its direct writes stay
            // local, but a nested `uplevel 1` still reaches this procedure's
            // caller and must participate in the summary.
            (false, 0) => {
                walk_script(
                    &body.statements,
                    params,
                    registry,
                    bindings,
                    namespace,
                    info,
                    substitutions,
                );
            }
            // `uplevel #0` selects the global frame, which is owned by the
            // global-write summary rather than this caller-frame projection.
            (true, 0) => {}
            _ => record_body_past_caller(
                body,
                ir_frame_level(*absolute, *frame_shift),
                registry,
                bindings,
                namespace,
                info,
                0,
            ),
        },
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                walk_script(
                    &c.body.statements,
                    params,
                    registry,
                    bindings,
                    namespace,
                    info,
                    substitutions,
                );
            }
            if let Some(e) = else_body {
                walk_script(
                    &e.statements,
                    params,
                    registry,
                    bindings,
                    namespace,
                    info,
                    substitutions,
                );
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            walk_script(
                &init.statements,
                params,
                registry,
                bindings,
                namespace,
                info,
                substitutions,
            );
            walk_script(
                &next.statements,
                params,
                registry,
                bindings,
                namespace,
                info,
                substitutions,
            );
            walk_script(
                &body.statements,
                params,
                registry,
                bindings,
                namespace,
                info,
                substitutions,
            );
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. } => {
            walk_script(
                &body.statements,
                params,
                registry,
                bindings,
                namespace,
                info,
                substitutions,
            );
        }
        Statement::Block {
            body,
            namespace: body_namespace,
            ..
        } => walk_script(
            &body.statements,
            params,
            registry,
            bindings,
            body_namespace,
            info,
            substitutions,
        ),
        Statement::Switch {
            arms, default_body, ..
        } => {
            for arm in arms {
                if let Some(b) = &arm.body {
                    walk_script(
                        &b.statements,
                        params,
                        registry,
                        bindings,
                        namespace,
                        info,
                        substitutions,
                    );
                }
            }
            if let Some(b) = default_body {
                walk_script(
                    &b.statements,
                    params,
                    registry,
                    bindings,
                    namespace,
                    info,
                    substitutions,
                );
            }
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            walk_script(
                &body.statements,
                params,
                registry,
                bindings,
                namespace,
                info,
                substitutions,
            );
            for h in handlers {
                walk_script(
                    &h.body.statements,
                    params,
                    registry,
                    bindings,
                    namespace,
                    info,
                    substitutions,
                );
            }
            if let Some(f) = finally_body {
                walk_script(
                    &f.statements,
                    params,
                    registry,
                    bindings,
                    namespace,
                    info,
                    substitutions,
                );
            }
        }
        _ => {}
    }
}

/// A substitution runs in the surrounding frame. Record calls, aliases and
/// scripts run in a selected frame from the same structured words the
/// outer-scope walk reads. `span` is the span of the statement they are in.
fn record_embedded_frame_effects(
    substitutions: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    span: tcl_lexer::Span,
    params: &[String],
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
) {
    for words in substitutions.all_commands() {
        let Some((head, args)) = words.split_first() else {
            continue;
        };
        let Some(command) = head.literal() else {
            info.note_computed_command(true);
            continue;
        };
        if let Some(bindings) = bindings {
            bindings.for_each_resolved_command_words(words, namespace, |target, invocation| {
                if !target.registry_backed {
                    record_plain_call(&target.command, info);
                } else if replaces_frame(registry, &target.command) {
                    widen_for_frame_replacement(info);
                } else if registry
                    .frame_effect(&target.command)
                    .is_some_and(|spec| spec.layout == FrameArgLayout::AliasPairs)
                {
                    let written: Vec<_> = target
                        .prepended
                        .iter()
                        .map(String::as_str)
                        .chain(args.iter().map(|word| word.raw.as_str()))
                        .collect();
                    record_embedded_alias(invocation, &written, params, registry, info);
                }
            });
            for invocation in bindings.resolve_embedded_command(words, span, registry, namespace) {
                record_resolved_frame_body(
                    &invocation,
                    FrameLevel::Relative(0),
                    params,
                    registry,
                    bindings,
                    namespace,
                    &ExecutionNamespace::exact(namespace),
                    info,
                    0,
                );
            }
            continue;
        }
        if replaces_frame(registry, command) {
            widen_for_frame_replacement(info);
            continue;
        }
        let Some(spec) = registry.frame_effect(command) else {
            continue;
        };
        if spec.layout == FrameArgLayout::ScriptInSelectedFrame {
            let args: Vec<_> = args.iter().map(|word| word.text.clone()).collect();
            record_uplevel_call(spec, &args, registry, None, namespace, info);
        } else if spec.layout == FrameArgLayout::AliasPairs {
            let arguments: Vec<_> = args
                .iter()
                .map(crate::ir_helpers::CommandWord::invocation_word)
                .collect();
            let invocation =
                tcl_registry::InvocationWords::structured(head.invocation_word(), &arguments);
            let written: Vec<_> = args.iter().map(|word| word.raw.as_str()).collect();
            record_embedded_alias(invocation, &written, params, registry, info);
        }
    }
}

fn record_embedded_alias(
    words: tcl_registry::InvocationWords<'_>,
    written: &[&str],
    params: &[String],
    registry: &CommandRegistry,
    info: &mut UpvarInfo,
) {
    if let Some(resolved) = registry
        .resolve_structured_invocation(words, registry.own_surface_query())
        .resolved()
    {
        record_upvar_call(
            Some(&resolved.state_transitions()),
            written,
            params,
            info,
            registry,
        );
    }
}

/// The frame selected by a lowered `uplevel` statement.
pub(super) fn ir_frame_level(absolute: bool, shift: i32) -> FrameLevel {
    let Ok(shift) = u32::try_from(shift) else {
        return FrameLevel::Dynamic;
    };
    if absolute {
        FrameLevel::Absolute(shift)
    } else {
        FrameLevel::Relative(shift)
    }
}

/// Select a level from an already selected frame. A relative step from a
/// known absolute frame can fail before the selected body runs.
pub(super) fn compose_frame(current: FrameLevel, selection: FrameLevel) -> Option<FrameLevel> {
    match (current, selection) {
        (_, FrameLevel::Absolute(_)) => Some(selection),
        (_, FrameLevel::Relative(0)) => Some(current),
        (FrameLevel::Relative(current), FrameLevel::Relative(step)) => Some(
            current
                .checked_add(step)
                .map_or(FrameLevel::Dynamic, FrameLevel::Relative),
        ),
        (FrameLevel::Absolute(current), FrameLevel::Relative(step)) => {
            current.checked_sub(step).map(FrameLevel::Absolute)
        }
        _ => Some(FrameLevel::Dynamic),
    }
}

pub(super) fn selected_frame_context(
    current: FrameLevel,
    selection: ResolvedFrameBodySelection,
) -> Option<FrameLevel> {
    match selection {
        ResolvedFrameBodySelection::Current => Some(current),
        ResolvedFrameBodySelection::Selected(level) => compose_frame(current, level),
    }
}

/// Consume the shared binding/registry projection of an evaluated body.  The
/// command-binding layer alone owns alias-prefix insertion and body-word
/// positioning; this module only composes the selected variable frame into a
/// caller-effect summary.
#[allow(clippy::too_many_arguments)]
fn record_resolved_frame_body(
    invocation: &ResolvedBindingInvocation,
    current: FrameLevel,
    params: &[String],
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    execution_namespace: &ExecutionNamespace,
    info: &mut UpvarInfo,
    depth: u32,
) {
    let body = invocation.resolved_frame_body(registry, bindings, execution_namespace);
    match body {
        ResolvedFrameBody::Readable { source, selection } => {
            if let Some(selected) = selected_frame_context(current, selection) {
                record_readable_frame_body(
                    &source, selected, params, registry, bindings, namespace, info, depth,
                );
            }
        }
        ResolvedFrameBody::Opaque { selection } => {
            match selected_frame_context(current, selection) {
                // An arbitrary script evaluated directly in the caller can
                // read, write, or unset any caller cell — unless it is opaque
                // only because the module holds code it cannot see.
                Some(FrameLevel::Relative(1)) => {
                    if !record_seen_code_caller_body(
                        invocation,
                        registry,
                        bindings,
                        namespace,
                        execution_namespace,
                        info,
                        depth,
                    ) {
                        info.caller_frame_opaque_writes = true;
                    }
                    info.caller_frame_opaque_reads = true;
                }
                // Current-frame opacity is owned by dynamic_names; #0 is
                // owned by global_write_info.
                Some(FrameLevel::Relative(0) | FrameLevel::Absolute(0)) | None => {}
                Some(level) => {
                    widen_beyond_caller(info, level);
                    info.caller_frame_opaque_reads = true;
                }
            }
        }
        ResolvedFrameBody::NotApplicable | ResolvedFrameBody::KnownError => {}
    }
}

/// A body run in the direct caller that
/// [`ResolvedBindingInvocation::resolved_frame_body`] calls opaque only
/// because the module holds code it cannot see — a constructed `[list …]`
/// whose constructor some module-wide effect nothing can bound may have
/// replaced. Read as the code the module can see builds it
/// ([`ResolvedBindingInvocation::frame_body_of_seen_code`]), a script that
/// writes only names it spells, in the caller alone, records them as
/// [`UpvarInfo::caller_frame_spelled_writes`] and answers `true`; any other
/// records nothing and answers `false`.
fn record_seen_code_caller_body(
    invocation: &ResolvedBindingInvocation,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    execution_namespace: &ExecutionNamespace,
    info: &mut UpvarInfo,
    depth: u32,
) -> bool {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return false;
    }
    let ResolvedFrameBody::Readable { source, .. } =
        invocation.frame_body_of_seen_code(registry, bindings, execution_namespace)
    else {
        return false;
    };
    let module = lower_frame_body(&source, registry);
    // Whatever its heads' spelling: an absolute head (`::source`, `::helper`)
    // needs no run-time namespace, so the gate in
    // `record_upframe_body_at_depth` would not ask.
    if !body_spells_its_writes(&module.top_level, registry, bindings) {
        return false;
    }
    let mut seen = UpvarInfo::default();
    record_upframe_body_at_depth(
        &module.top_level,
        false,
        registry,
        Some(bindings),
        namespace,
        &mut seen,
        depth + 1,
    );
    let spelled = !seen.caller_frame_unspelled_writes()
        && seen.frame_reach == FrameReach::NoFurtherThanTheCaller
        && seen.uplevel_forwarded_calls.is_empty();
    if spelled {
        info.uplevel_literal_writes
            .extend(seen.uplevel_literal_writes);
        info.caller_frame_spelled_writes = SpelledCallerWrites::UnlessShadowed;
    }
    spelled
}

/// Lower a readable frame body under the registry's own grammar.
pub(super) fn lower_frame_body(source: &str, registry: &CommandRegistry) -> crate::ir::Module {
    let config = registry
        .profile()
        .map_or_else(tcl_lexer::LexerConfig::default, |profile| {
            tcl_lexer::LexerConfig::from_grammar(profile.grammar)
        });
    let mut lowerer =
        crate::lowering::Lowerer::with_config(registry, config).with_dialect(registry.profile());
    lowerer.lower(source);
    lowerer.finish_module_before_callbacks(source)
}

#[allow(clippy::too_many_arguments)]
fn record_readable_frame_body(
    source: &str,
    selected: FrameLevel,
    params: &[String],
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    info: &mut UpvarInfo,
    depth: u32,
) {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        info.caller_frame_opaque_writes = true;
        info.caller_frame_opaque_reads = true;
        return;
    }
    match selected {
        FrameLevel::Absolute(0) => {}
        level @ (FrameLevel::Relative(2..) | FrameLevel::Absolute(1..) | FrameLevel::Dynamic) => {
            info.caller_frame_opaque_reads = true;
            record_body_past_caller(
                &lower_frame_body(source, registry).top_level,
                level,
                registry,
                Some(bindings),
                namespace,
                info,
                depth + 1,
            );
        }
        FrameLevel::Relative(0 | 1) => {
            let module = lower_frame_body(source, registry);
            if selected.is_current_frame() {
                let mut substitutions = BodySubstitutions::new(registry);
                walk_script(
                    &module.top_level.statements,
                    params,
                    registry,
                    Some(bindings),
                    namespace,
                    info,
                    &mut substitutions,
                );
            } else {
                info.note_computed_command(body_runs_computed_command(&module.top_level, registry));
                record_upframe_body_at_depth(
                    &module.top_level,
                    false,
                    registry,
                    Some(bindings),
                    namespace,
                    info,
                    depth + 1,
                );
            }
        }
    }
}

/// An ordinary call shares values rather than frames. It remains composition
/// input only because a user procedure may itself reach past its caller.
fn record_plain_call(command: &str, info: &mut UpvarInfo) {
    info.plain_calls.insert(command.to_owned());
}

/// Record a frame effect that lands **past** the direct caller — an
/// `upvar 2` / `uplevel 2` / `uplevel #3`, or a level word nothing static can
/// place.
///
/// The call-site barrier preserves the opaque write. The selected level
/// carries its remaining distance through ordinary call edges. A computed or
/// absolute level may be the direct caller's, which the callee then reads
/// (#3516).
pub(super) fn widen_beyond_caller(info: &mut UpvarInfo, level: FrameLevel) {
    debug_assert!(
        !level.is_current_frame() && !level.is_caller_frame() && !level.is_global_frame()
    );
    info.beyond_caller.insert(level);
    info.caller_frame_opaque_writes = true;
    info.caller_frame_opaque_reads |= !matches!(level, FrameLevel::Relative(_));
    info.frame_reach = FrameReach::PastTheCaller;
}

/// Record a script that runs at `level`, past the direct caller, with the
/// frames further out that the commands in it select.
fn record_body_past_caller(
    body: &Script,
    level: FrameLevel,
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
    depth: u32,
) {
    widen_beyond_caller(info, level);
    record_nested_upframe_effects(body, level, registry, bindings, namespace, info, depth);
}

/// Summarise the registry's alias pairs. For a substituted source only,
/// the retained argv spelling can identify a bare procedure parameter.
fn record_upvar_call(
    transitions: Option<&tcl_registry::StateTransitions>,
    args: &[impl AsRef<str>],
    params: &[String],
    info: &mut UpvarInfo,
    registry: &CommandRegistry,
) {
    let Some(transitions) = transitions else {
        widen_beyond_caller(info, FrameLevel::Dynamic);
        return;
    };
    // A native alias can retain the computed operand in its pair. Some
    // resolvers instead report only a widening for that operand.
    let mut dynamic_alias_coverage = BTreeMap::new();
    for fact in transitions.facts() {
        let alias = match &fact.transition {
            StateTransition::VariableCellAlias(alias) => alias,
            StateTransition::Widen(widening)
                if widening
                    .domains
                    .contains(&StateTransitionDomain::VariableCells) =>
            {
                if let TransitionSubject::Unknown { argument_index, .. } = &widening.subject {
                    dynamic_alias_coverage
                        .entry(*argument_index)
                        .or_insert(false);
                } else {
                    widen_beyond_caller(info, FrameLevel::Dynamic);
                }
                continue;
            }
            _ => continue,
        };
        let tcl_registry::VariableAliasTarget::CallerSelectedFrame { frame, variable } =
            &alias.target
        else {
            continue;
        };
        for subject in [&alias.local, variable] {
            if let TransitionSubject::Unknown { argument_index, .. } = subject {
                dynamic_alias_coverage.insert(*argument_index, true);
            }
        }
        let level = frame.frame_level(registry).unwrap_or(FrameLevel::Dynamic);
        match level {
            FrameLevel::Relative(0) | FrameLevel::Absolute(0) => {}
            FrameLevel::Relative(1) => {
                let source = variable.literal();
                let local = alias.local.literal().filter(|name| is_literal_name(name));
                let written = args.get(alias.words.target).map_or("", AsRef::as_ref);
                record_caller_alias(source, written, local, params, info, registry);
            }
            _ => widen_beyond_caller(info, level),
        }
    }
    if dynamic_alias_coverage.values().any(|covered| !covered) {
        widen_beyond_caller(info, FrameLevel::Dynamic);
    }
}

fn record_caller_alias(
    source: Option<&str>,
    written: &str,
    local: Option<&str>,
    params: &[String],
    info: &mut UpvarInfo,
    registry: &CommandRegistry,
) {
    if local.is_none() {
        info.unnameable_local_aliases
            .insert(source.unwrap_or(written).to_owned());
    }
    if let Some(name) = source.filter(|name| is_literal_name(name)) {
        if let Some(local) = local {
            info.literal_targets
                .insert(local.to_owned(), name.to_owned());
        } else {
            info.uplevel_literal_writes.insert(name.to_owned());
        }
        return;
    }
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    if source.is_none()
        && let Some(param) = is_dollar_param_ref(written, config)
    {
        if is_variadic_formal_name(param) {
            if let Some(local) = local {
                info.args_tail_upvar.push(local.to_owned());
                return;
            }
        } else if params.iter().any(|name| name == param) {
            if let Some(local) = local {
                info.param_targets
                    .insert(local.to_owned(), param.to_owned());
            } else {
                info.uplevel_param_writes.insert(param.to_owned());
            }
            return;
        }
    }
    info.has_unresolvable_caller_target = true;
}

/// `uplevel ?level? arg …` — the concatenated `arg`s run as a script in the
/// frame the level selects.
///
/// Three body shapes are distinguishable, and only the third is opaque:
///
/// * a **brace literal** never reaches here — the lowering turned it into
///   [`Statement::UpFrame`], handled by [`record_upframe_body`];
/// * a **fully literal constructed list with an absolute head** (`[list ::set
///   v 1]`) has namespace-invariant result words, so
///   [`record_constructed_body`] can read it;
/// * anything else (`$body`, `[build]`, `"$a $b"`) is arbitrary code —
///   widen both directions.
fn record_uplevel_call(
    spec: FrameEffectSpec,
    args: &[String],
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
) {
    let (level, rest) = resolve_frame_args(spec, args, registry);
    if !level.is_caller_frame() {
        // Same reasoning as `record_upvar_call`: `uplevel 0` stays in the
        // callee's own frame and `uplevel #0` runs in the global one, so
        // neither touches the caller; any other level does, somewhere this
        // summary cannot name.
        if !level.is_global_frame() && !level.is_current_frame() {
            widen_beyond_caller(info, level);
            info.caller_frame_opaque_reads = true;
        }
        return;
    }
    // `uplevel` concat-joins every remaining word into one script (its
    // `SCRIPT_CONCATENATES_ARGS` trait). A single constructed-list word is
    // the readable case; a multi-word join is not worth reassembling.
    if let [single] = rest
        && record_constructed_body(single, registry, bindings, namespace, info)
    {
        return;
    }
    info.caller_frame_opaque_writes = true;
    info.caller_frame_opaque_reads = true;
}

/// The statements of an inlined `uplevel 1 {literal}` body: every literal
/// name it assigns is a caller-frame write.
///
/// A body statement whose target is *not* a plain literal name means the
/// body writes somewhere this summary cannot name, so widen — the same
/// direction the constructed-list path takes.
fn record_upframe_body(
    body: &Script,
    source_body_is_braced: bool,
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
) {
    record_upframe_body_at_depth(
        body,
        source_body_is_braced,
        registry,
        bindings,
        namespace,
        info,
        0,
    );
}

/// Whether the original `uplevel` body was an unsubstituted brace word.
///
/// A body recovered from `$tmp` after lowering a `[list ...]` constructor is
/// readable, but its relative command heads still resolve in the selected
/// caller namespace. The original token snapshot is the source-of-truth for
/// that distinction; the lowered body alone cannot recover it after `set`
/// becomes `AssignConst`.
fn upframe_body_is_braced(tokens: Option<&CommandTokens>) -> bool {
    let Some(tokens) = tokens else {
        return false;
    };
    let Some(argument_index) = tokens.words().len().checked_sub(2) else {
        return false;
    };
    tokens.arg_is_braced_literal(argument_index)
}

/// Record a body that is already known to execute in the direct caller frame.
/// Nested `uplevel 0` preserves that frame; nested relative levels beyond zero
/// reach past it and must not disappear from the summary.
fn record_upframe_body_at_depth(
    body: &Script,
    source_body_is_braced: bool,
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
    depth: u32,
) {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        info.caller_frame_opaque_writes = true;
        info.caller_frame_opaque_reads = true;
        return;
    }
    let projection = bindings.map_or_else(
        || tcl_registry::VariableWriteProjection {
            literal_names: crate::ir_helpers::defs_from_ir_script(body),
            opaque_variable_frame: super::global_write_info::script_has_dynamic_write_target(body),
            ..tcl_registry::VariableWriteProjection::default()
        },
        |bindings| {
            super::global_write_info::script_value_write_projection(
                body, registry, bindings, namespace,
            )
        },
    );
    // One walk over the relative heads: whether there is any, and whether each
    // is the registry's command wherever the module can tell — then the
    // projection's names are what the script writes, unless code the module
    // cannot see shadows a head in the caller's namespace.
    let mut requires_runtime_resolution = false;
    let other_head = crate::ir_helpers::any_runtime_selected_command_head(body, registry, |head| {
        requires_runtime_resolution = true;
        bindings.is_none_or(|bindings| !bindings.relative_head_is_the_registry_command(head))
    });
    let registry_heads = requires_runtime_resolution
        && !other_head
        && bindings.is_some_and(|bindings| body_spells_its_writes(body, registry, bindings));
    let projected_names: BTreeSet<String> =
        if source_body_is_braced || !requires_runtime_resolution || registry_heads {
            projection.literal_names.into_iter().collect()
        } else {
            BTreeSet::new()
        };
    if let Some(bindings) = bindings {
        compose_selected_frame_alias_writes(
            body,
            &projected_names,
            projection.opaque_variable_frame,
            registry,
            bindings,
            info,
            depth + 1,
        );
    }
    for name in projected_names {
        if is_literal_name(&name) {
            info.uplevel_literal_writes.insert(name);
        } else {
            info.caller_frame_opaque_writes = true;
        }
    }
    info.caller_frame_opaque_writes |= projection.opaque_variable_frame;

    // A relative `uplevel` evaluates in the *target frame's* namespace. The
    // procedure's defining namespace is therefore not a sound substitute for
    // resolving an unqualified head: a caller-local alias can turn it into an
    // arbitrary variable write. Keep literal names as useful hints, but widen
    // unless every directly evaluated command spelling is absolute. Where
    // every relative head is the registry's command as far as the module can
    // tell, only unseen code could shadow one, which a diagnostic does not
    // assume (`caller_frame_spelled_writes`).
    if requires_runtime_resolution {
        if registry_heads {
            info.caller_frame_spelled_writes = SpelledCallerWrites::UnlessShadowed;
        } else {
            info.caller_frame_opaque_writes = true;
        }
        info.caller_frame_opaque_reads = true;
    }
    record_nested_upframe_effects(
        body,
        FrameLevel::DEFAULT,
        registry,
        bindings,
        namespace,
        info,
        depth + 1,
    );
}

/// Whether `body`, run in the caller's frame, writes there only names its
/// write projection can spell. Every command it runs, at any depth and in any
/// `[…]` substitution, relative head or absolute, must be the registry's
/// command wherever the module can tell
/// ([`ModuleCommandBindings::relative_head_is_the_registry_command`]): a
/// procedure of the module may `upvar 1` a name the script never spells, and
/// one the module does not hold may do anything. No statement may write a
/// computed name or run a computed script in that frame
/// ([`crate::dynamic_names::statement_barrier`]), nor source a file, whose
/// code the module cannot see. The registry's frame-crossing commands that
/// remain (`uplevel`, `upvar`) are composed by
/// [`record_upframe_body_at_depth`] itself.
fn body_spells_its_writes(
    body: &Script,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
) -> bool {
    let declared = bindings.declared_frame_effects();
    let config = crate::dynamic_names::lexer_config_for(registry);
    let registry_command = |head: &str| {
        let tail = head.strip_prefix("::").unwrap_or(head);
        bindings.relative_head_is_the_registry_command(tail)
    };
    let mut spelled = true;
    crate::ir::for_each_statement(body, &mut |stmt| {
        if !spelled {
            return;
        }
        let head_ok = match stmt {
            Statement::Call { command, .. } | Statement::Barrier { command, .. } => {
                registry_command(command)
            }
            _ => true,
        };
        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        spelled = head_ok
            && !embedded.opaque
            && embedded.all_commands().all(|words| {
                words
                    .first()
                    .and_then(crate::ir_helpers::CommandWord::literal)
                    .is_some_and(registry_command)
            })
            && !crate::dynamic_names::statement_barrier(stmt, registry, &declared, config).writes
            && !crate::unseen_effects::statement_sources_a_file(stmt, registry);
    });
    spelled
}

/// Compose variable-cell aliases established inside a body which already runs
/// in the direct caller frame.  The write projector deliberately reports the
/// local spelling (`upvar 0 x local; set local 1` reports `local`); registry
/// transitions supply the cell identity needed to add `x`.  We retain the raw
/// local as a conservative may-write because the summary is path-insensitive
/// and the write may precede the alias on another path.
#[allow(clippy::too_many_arguments)]
fn compose_selected_frame_alias_writes(
    script: &Script,
    projected_names: &BTreeSet<String>,
    opaque_write: bool,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    info: &mut UpvarInfo,
    depth: u32,
) {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        info.caller_frame_opaque_writes = true;
        return;
    }
    let any_write = opaque_write || !projected_names.is_empty();
    for stmt in &script.statements {
        if !stmt.is_executable_invocation() {
            continue;
        }
        if let Statement::Call { command, .. } | Statement::Barrier { command, .. } = stmt {
            let execution_namespace = ExecutionNamespace::RuntimeSelected;
            if let Some(command_namespace) = execution_namespace.for_head(command) {
                for invocation in bindings.resolve_statement(stmt, registry, command_namespace) {
                    compose_selected_alias_facts(
                        &invocation.facts,
                        projected_names,
                        any_write,
                        registry,
                        info,
                    );
                }
            }
        }

        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        for words in embedded.all_commands() {
            let Some(head) = words
                .first()
                .and_then(crate::ir_helpers::CommandWord::literal)
            else {
                continue;
            };
            let execution_namespace = ExecutionNamespace::RuntimeSelected;
            let Some(command_namespace) = execution_namespace.for_head(head) else {
                continue;
            };
            for facts in bindings.resolve_command_words(words, registry, command_namespace) {
                compose_selected_alias_facts(&facts, projected_names, any_write, registry, info);
            }
        }

        // A nested frame selector installs aliases in a different frame. All
        // other structural bodies preserve the caller frame and participate
        // in this conservative, path-insensitive union.
        if matches!(stmt, Statement::UpFrame { .. }) {
            continue;
        }
        for nested in crate::ir_helpers::nested_bodies(stmt) {
            compose_selected_frame_alias_writes(
                nested,
                projected_names,
                opaque_write,
                registry,
                bindings,
                info,
                depth + 1,
            );
        }
    }
}

enum SelectedAliasTarget {
    SameExact(String),
    SameOpaque,
    Past(FrameLevel),
    Unplaced,
    Other,
}

fn selected_alias_target(
    target: &tcl_registry::VariableAliasTarget,
    registry: &CommandRegistry,
) -> SelectedAliasTarget {
    let tcl_registry::VariableAliasTarget::CallerSelectedFrame { frame, variable } = target else {
        return SelectedAliasTarget::Other;
    };
    let Some(level) = frame.frame_level(registry) else {
        // Tcl rejects the invocation before installing this pair.
        return SelectedAliasTarget::Other;
    };
    match compose_frame(FrameLevel::DEFAULT, level) {
        Some(FrameLevel::Relative(1)) => {
            variable
                .literal()
                .map_or(SelectedAliasTarget::SameOpaque, |name| {
                    SelectedAliasTarget::SameExact(
                        crate::naming::normalise_var_name(name).to_owned(),
                    )
                })
        }
        Some(FrameLevel::Dynamic) => SelectedAliasTarget::Unplaced,
        Some(FrameLevel::Absolute(0)) | None => SelectedAliasTarget::Other,
        Some(level) => SelectedAliasTarget::Past(level),
    }
}

fn compose_selected_alias_facts(
    facts: &tcl_registry::InvocationFacts,
    projected_names: &BTreeSet<String>,
    any_write: bool,
    registry: &CommandRegistry,
    info: &mut UpvarInfo,
) {
    let Some(transitions) = facts.state_transitions.declared() else {
        return;
    };
    for alias in transitions.variable_aliases() {
        let local_written = alias.writes_value
            || alias.local.literal().map_or(any_write, |local| {
                projected_names.contains(crate::naming::normalise_var_name(local))
            });
        if !local_written {
            continue;
        }
        match selected_alias_target(&alias.target, registry) {
            SelectedAliasTarget::SameExact(target) => {
                if !target.is_empty() {
                    info.uplevel_literal_writes.insert(target);
                }
            }
            SelectedAliasTarget::SameOpaque => info.caller_frame_opaque_writes = true,
            SelectedAliasTarget::Past(level) => widen_beyond_caller(info, level),
            SelectedAliasTarget::Unplaced => widen_beyond_caller(info, FrameLevel::Dynamic),
            SelectedAliasTarget::Other => {}
        }
    }
}

/// Compose the frames that the commands of `script` select with `current`,
/// the frame it already runs in: the direct caller's or one past it. The
/// ordinary value-write projection intentionally skips [`Statement::UpFrame`]
/// children because their writes are not in the enclosing script's frame;
/// this companion supplies the missing frame transform.
fn record_nested_upframe_effects(
    script: &Script,
    current: FrameLevel,
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
    depth: u32,
) {
    if crate::optimiser::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        widen_for_frame_replacement(info);
        return;
    }
    for stmt in &script.statements {
        if !stmt.is_executable_invocation() {
            continue;
        }
        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        if let Some(bindings) = bindings {
            for invocation in selected_frame_invocations(stmt, &embedded, registry, bindings, info)
            {
                record_selected_frame_invocation(
                    &invocation,
                    current,
                    registry,
                    bindings,
                    namespace,
                    info,
                    depth + 1,
                );
            }
        } else {
            if let Statement::Call { command, args, .. }
            | Statement::Barrier { command, args, .. } = stmt
            {
                record_selected_frame_command(command, args, current, registry, info);
            }
            for words in embedded.all_commands() {
                if let Some((head, args)) = words.split_first()
                    && let Some(command) = head.literal()
                {
                    let args: Vec<_> = args.iter().map(|word| word.text.clone()).collect();
                    record_selected_frame_command(command, &args, current, registry, info);
                }
            }
        }
        if let Statement::UpFrame {
            absolute,
            frame_shift,
            body,
            tokens,
            ..
        } = stmt
        {
            match compose_frame(current, ir_frame_level(*absolute, *frame_shift)) {
                // `#0` is global; global_write_info owns it, including its
                // nested level-zero bodies.
                Some(FrameLevel::Absolute(0)) | None => {}
                Some(FrameLevel::DEFAULT) => record_upframe_body_at_depth(
                    body,
                    upframe_body_is_braced(tokens.as_ref()),
                    registry,
                    bindings,
                    namespace,
                    info,
                    depth + 1,
                ),
                Some(level) => record_body_past_caller(
                    body,
                    level,
                    registry,
                    bindings,
                    namespace,
                    info,
                    depth + 1,
                ),
            }
            continue;
        }
        for body in crate::ir_helpers::nested_bodies(stmt) {
            record_nested_upframe_effects(
                body,
                current,
                registry,
                bindings,
                namespace,
                info,
                depth + 1,
            );
        }
    }
}

/// The registry commands that `stmt`, in a script run in a selected frame,
/// and its `[…]` words may run; the user procedures go to
/// [`UpvarInfo::selected_frame_calls`]. That frame's namespace resolves a
/// relative head, so each namespace that binds the head counts, and the
/// global one.
fn selected_frame_invocations(
    stmt: &Statement,
    embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    info: &mut UpvarInfo,
) -> Vec<ResolvedBindingInvocation> {
    let mut invocations = Vec::new();
    let mut note_call = |target: &crate::command_binding::ResolvedCommandTarget,
                         _: tcl_registry::InvocationWords<'_>| {
        if !target.registry_backed {
            info.selected_frame_calls.insert(target.command.clone());
        }
    };
    if let Statement::Call { command, .. } | Statement::Barrier { command, .. } = stmt {
        for namespace in bindings.runtime_selected_namespaces(command) {
            bindings.for_each_resolved_invocation(stmt, &namespace, &mut note_call);
            invocations.extend(bindings.resolve_statement(stmt, registry, &namespace));
        }
    }
    for words in embedded.all_commands() {
        let Some(head) = words
            .first()
            .and_then(crate::ir_helpers::CommandWord::literal)
        else {
            continue;
        };
        for namespace in bindings.runtime_selected_namespaces(head) {
            bindings.for_each_resolved_command_words(words, &namespace, &mut note_call);
            invocations.extend(bindings.resolve_embedded_command(
                words,
                stmt.span(),
                registry,
                &namespace,
            ));
        }
    }
    invocations
}

fn record_selected_frame_invocation(
    invocation: &ResolvedBindingInvocation,
    current: FrameLevel,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    namespace: &str,
    info: &mut UpvarInfo,
    depth: u32,
) {
    if replaces_frame(registry, &invocation.facts.canonical_command) {
        widen_for_frame_replacement(info);
    }
    match invocation.facts.frame_effect {
        Some(spec) if spec.layout == FrameArgLayout::AliasPairs => {
            let (level, _) = resolve_frame_args(spec, &invocation.arguments, registry);
            record_level_past_caller(current, level, info);
        }
        _ => record_resolved_frame_body(
            invocation,
            current,
            &[],
            registry,
            bindings,
            namespace,
            &ExecutionNamespace::RuntimeSelected,
            info,
            depth,
        ),
    }
}

/// [`record_selected_frame_invocation`] where the module's bindings are not
/// known: the registry's own grammar places the frame.
fn record_selected_frame_command(
    command: &str,
    args: &[String],
    current: FrameLevel,
    registry: &CommandRegistry,
    info: &mut UpvarInfo,
) {
    if replaces_frame(registry, command) {
        widen_for_frame_replacement(info);
    }
    if let Some(spec) = registry.frame_effect(command)
        && matches!(
            spec.layout,
            FrameArgLayout::AliasPairs | FrameArgLayout::ScriptInSelectedFrame
        )
    {
        let (level, _) = resolve_frame_args(spec, args, registry);
        record_level_past_caller(current, level, info);
    }
}

fn record_level_past_caller(current: FrameLevel, selection: FrameLevel, info: &mut UpvarInfo) {
    if let Some(level) = compose_frame(current, selection)
        && !level.is_caller_frame()
        && !level.is_global_frame()
    {
        widen_beyond_caller(info, level);
    }
}

/// Read a `[list CMD ARG…]` body word, recording the caller-frame names the
/// constructed command writes.  Returns `false` when the word is not a
/// readable constructed list, so the caller can widen.
///
/// `[list …]` is recognised through the registry's
/// [`ReturnElements::ListOfArgs`](tcl_registry::ReturnElements) — the same
/// fact the concat rules read — not by matching the name `list`.
fn record_constructed_body(
    word: &str,
    registry: &CommandRegistry,
    bindings: Option<&ModuleCommandBindings>,
    namespace: &str,
    info: &mut UpvarInfo,
) -> bool {
    let Some(bindings) = bindings else {
        return false;
    };
    let Some(constructed) =
        crate::command_binding::constructed_script_words(word, registry, bindings, namespace)
    else {
        return false;
    };
    let Some((command, cargs)) = constructed.split_first() else {
        return false;
    };
    // The constructed script runs in the selected caller frame, so an
    // unqualified command word resolves there rather than in this procedure's
    // namespace. The constructor is statically known, but its result's head
    // is not namespace-invariant: a caller-local `set`/`worker` alias can
    // write or read arbitrary variables. Preserve exact handling only for an
    // explicitly absolute command spelling.
    if !command.starts_with("::") {
        info.caller_frame_opaque_writes = true;
        info.caller_frame_opaque_reads = true;
        return true;
    }
    let arg_refs: Vec<&str> = cargs.iter().map(String::as_str).collect();
    if let Some(invocation) =
        registry.resolve_invocation(command, &arg_refs, registry.own_surface_query())
    {
        // A registry command: its own `VarWrite` roles say which words name
        // the variables it creates, and they name them in whatever frame it
        // runs in — here, the caller's.
        let facts = invocation.facts();
        let indices: Vec<usize> = facts
            .arg_roles
            .iter()
            .filter(|(_, role)| *role == ArgRole::VarWrite)
            .map(|(index, _)| facts.argument_offset + usize::from(*index))
            .collect();
        if indices.is_empty() {
            // A known command that writes no variable (`uplevel 1 [list
            // puts hi]`) has no caller-frame effect at all.
            return true;
        }
        for idx in indices {
            let Some(target) = arg_refs.get(idx) else {
                continue;
            };
            if is_literal_name(target) {
                info.uplevel_literal_writes.insert((*target).to_string());
            } else {
                // Constructor projection returns evaluated Tcl values, not
                // source expressions. A value such as `$name` came from a
                // quoted literal operand and names that literal variable; it
                // must never be reinterpreted as parameter substitution.
                info.caller_frame_opaque_writes = true;
            }
        }
        return true;
    }
    // Not a registry command — a candidate user proc. Its own `upvar 1`
    // reaches *this* proc's caller, one frame further out than a plain call
    // would, but only the module-wide pass can resolve it.
    info.uplevel_forwarded_calls
        .push((command.clone(), cargs.to_vec()));
    true
}

/// The defaults of the parameters whose value names a caller-frame variable
/// in `info`, read from the procedure's parameter list `params_raw` under
/// the document's word rules ([`UpvarInfo::param_defaults`]).
pub(super) fn name_param_defaults(
    info: &UpvarInfo,
    params_raw: &str,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> BTreeMap<String, Option<String>> {
    let named: BTreeSet<&str> = info
        .param_targets
        .values()
        .chain(info.uplevel_param_writes.iter())
        .map(String::as_str)
        .collect();
    if named.is_empty() {
        return BTreeMap::new();
    }
    match crate::signature_scan::params::parse_param_list_strict(params_raw, rules) {
        Ok(formals) => formals
            .into_iter()
            .filter(|formal| named.contains(formal.name.as_str()))
            .filter_map(|formal| Some((formal.name, Some(formal.default?))))
            .collect(),
        Err(_) => named
            .into_iter()
            .map(|name| (name.to_owned(), None))
            .collect(),
    }
}

/// Compose a callee's caller-frame effects into `info`, for a
/// `uplevel <caller frame> [list callee ARG…]` forward.
///
/// The callee's `upvar 1` binds a name in *its* caller's frame — which,
/// because the constructed script runs in `info`'s own caller's frame, is
/// that same frame.  So each of the callee's caller-frame names becomes one
/// of `info`'s, translated through the constructed argument list:
/// every retained constructor argument is a source-proven literal Tcl value;
/// a simple value contributes that literal name and anything outside the
/// summary's name grammar widens.
///
/// tclsh 9.0.4 / 8.6.14, identical: with
/// `proc worker {nvar} {upvar 1 $nvar v; set v WORKED}` and
/// `proc wrapper {} {uplevel 1 [list worker target]}`, calling `wrapper`
/// leaves `target` set in *wrapper's* caller — while the
/// plain-call spelling `proc wrapper2 {nvar} {worker $nvar}` raises
/// `can't read "target": no such variable`.
pub(super) fn compose_forwarded(
    callee: &UpvarInfo,
    callee_params: &[String],
    constructed: &[String],
    info: &mut UpvarInfo,
) {
    if callee.has_unresolvable_caller_target
        || callee.caller_frame_opaque_writes
        || !callee.args_tail_upvar.is_empty()
        || !callee.caller_name_lists.is_empty()
    {
        info.caller_frame_opaque_writes = true;
    }
    if callee.caller_frame_spelled_writes == SpelledCallerWrites::UnlessShadowed {
        info.caller_frame_spelled_writes = SpelledCallerWrites::UnlessShadowed;
    }
    if callee.caller_frame_opaque_reads {
        info.caller_frame_opaque_reads = true;
    }
    info.note_called_command(callee.computed_command);
    for name in callee
        .literal_targets
        .values()
        .chain(callee.uplevel_literal_writes.iter())
    {
        info.uplevel_literal_writes.insert(name.clone());
    }
    for param_name in callee
        .param_targets
        .values()
        .chain(callee.uplevel_param_writes.iter())
    {
        let Some(idx) = callee_params.iter().position(|p| p == param_name) else {
            continue;
        };
        let arg = match constructed.get(idx) {
            Some(arg) => arg.as_str(),
            None => match callee.default_name(param_name) {
                OmittedName::Names(name) => name,
                OmittedName::Unplaceable => {
                    info.caller_frame_opaque_writes = true;
                    continue;
                }
                OmittedName::Raises => continue,
            },
        };
        if is_literal_name(arg) {
            info.uplevel_literal_writes.insert(arg.to_owned());
        } else {
            info.caller_frame_opaque_writes = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Script;
    use crate::lowering::lower_to_ir;
    use tcl_registry::CommandRegistry;

    fn lower(src: &str) -> Script {
        let m = lower_to_ir(src, &CommandRegistry::build_default());
        m.top_level
    }

    fn module_proc_info(src: &str, qname: &str) -> UpvarInfo {
        let registry = CommandRegistry::build_default();
        let module = lower_to_ir(src, &registry);
        let (bindings, alias_trace) =
            ModuleCommandBindings::analyse_with_alias_trace(&module, &registry);
        let procedure = module.procedures.get(qname).expect("procedure");
        collect_upvar_targets_with_bindings(
            &procedure.body,
            &procedure.params,
            &registry,
            &bindings,
            &procedure.execution_namespace,
            &mut BodySubstitutions::new(&registry),
            alias_trace,
        )
    }

    #[test]
    fn empty_body_has_no_upvars() {
        let body = lower("");
        let info = collect_upvar_targets(&body, &[]);
        assert!(info.is_empty());
    }

    #[test]
    fn literal_target_recorded() {
        let body = lower("upvar 1 caller_x x");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("x"), Some(&"caller_x".to_string()),);
        assert!(info.param_targets.is_empty());
        assert!(info.args_tail_upvar.is_empty());
    }

    #[test]
    fn multiple_literal_targets_recorded() {
        let body = lower("upvar 1 a la b lb c lc");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("la"), Some(&"a".to_string()));
        assert_eq!(info.literal_targets.get("lb"), Some(&"b".to_string()));
        assert_eq!(info.literal_targets.get("lc"), Some(&"c".to_string()));
    }

    #[test]
    fn param_target_recorded_when_param_exists() {
        let body = lower("upvar 1 $name x");
        let info = collect_upvar_targets(&body, &["name".to_string()]);
        assert_eq!(info.param_targets.get("x"), Some(&"name".to_string()));
        assert!(info.literal_targets.is_empty());
    }

    #[test]
    fn dollar_var_skipped_when_not_a_param() {
        let body = lower("upvar 1 $foo x");
        let info = collect_upvar_targets(&body, &["bar".to_string()]);
        // $foo is not a param (only `bar` is); not classifiable per-name —
        // and the summary must say so, not silently under-approximate: the
        // callee can write ANY caller variable through the alias.
        assert!(info.param_targets.is_empty());
        assert!(info.literal_targets.is_empty());
        assert!(info.has_unresolvable_caller_target);
    }

    #[test]
    fn fully_dynamic_source_widens_summary() {
        // `upvar 1 [pick] x` / an array-element source — the caller-side
        // name is runtime state; the flag must be set so the call site
        // widens to an opaque caller-frame clobber.
        for src in ["upvar 1 [pick] x", "upvar 1 a($i) x"] {
            let body = lower(src);
            let info = collect_upvar_targets(&body, &[]);
            assert!(
                info.has_unresolvable_caller_target,
                "{src} must widen the summary"
            );
        }
        // Resolvable shapes must NOT set the flag.
        let body = lower("upvar 1 caller_x x\nupvar 1 $p y");
        let info = collect_upvar_targets(&body, &["p".to_string()]);
        assert!(!info.has_unresolvable_caller_target);
    }

    #[test]
    fn args_tail_upvar_recorded() {
        let body = lower("upvar 1 $args y");
        let info = collect_upvar_targets(&body, &["args".to_string()]);
        // `args` triggers the trailing-vararg path regardless of
        // its position in the param list.
        assert_eq!(info.args_tail_upvar, vec!["y".to_string()]);
        assert!(info.param_targets.is_empty());
    }

    #[test]
    fn level_omitted_defaults_to_one() {
        // No leading level word: `upvar src dst`.
        let body = lower("upvar caller_x x");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("x"), Some(&"caller_x".to_string()),);
    }

    #[test]
    fn level_hash_zero_is_not_a_caller_frame_binding() {
        // TN — `upvar #0 g local_g` binds the **global** `g`, not the
        // caller's, however deep the call stack is (tclsh 9.0.4 / 8.6.14:
        // `proc deep {} {upvar #0 gvar g; set g DEEP}` called two frames
        // down sets `::gvar`).  Reporting it as a caller-frame def would
        // mark an unrelated *local* named `g` defined in every caller.
        // `global_write_info` owns the real, global effect.
        let body = lower("upvar #0 g local_g");
        let info = collect_upvar_targets(&body, &[]);
        assert!(info.literal_targets.is_empty(), "got {info:?}");
        assert!(!info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn level_zero_is_the_callees_own_frame_and_contributes_nothing() {
        // TN — `upvar 0 x y` aliases the *callee's own* local `x` (tclsh
        // 9.0.4 / 8.6.14: `upvar 0 target alias` inside a proc whose caller
        // has `target` reads `can't read "alias"`), so no caller effect.
        let body = lower("upvar 0 x y");
        let info = collect_upvar_targets(&body, &[]);
        assert!(info.is_empty(), "got {info:?}");
    }

    #[test]
    fn level_beyond_the_caller_widens_rather_than_binding() {
        // `upvar 2 far f` writes the caller's *caller*. Naming `far` as a
        // caller-frame def would be wrong; dropping it would hide the write
        // from the frame that does receive it. Widen — the abstain-toward-
        // silence direction (tclsh 9.0.4 / 8.6.14: `proc gp {} {upvar 2 far
        // f; set f FAR}` through one intermediate frame sets the
        // grandparent's `far`).
        for src in ["upvar 2 far f", "upvar #3 far f", "upvar $lvl a b"] {
            let body = lower(src);
            let info = collect_upvar_targets(&body, &["lvl".to_string()]);
            assert!(
                info.caller_frame_opaque_writes,
                "{src} must widen; got {info:?}"
            );
            assert!(info.literal_targets.is_empty(), "{src}: got {info:?}");
        }
    }

    #[test]
    fn level_word_presence_follows_argument_count_parity() {
        // `upvar $lvl a b` — three words, so `$lvl` is the level and
        // `(a, b)` is the pair. A text-sniffing level test saw no level here
        // and paired `($lvl, a)`, losing the binding (tclsh 9.0.4 / 8.6.14:
        // `proc t4 {lvl} {upvar $lvl a b; set b 4}` really does set the
        // caller's `a`).  The level is dynamic, so the summary widens.
        let body = lower("upvar $lvl a b");
        let info = collect_upvar_targets(&body, &["lvl".to_string()]);
        assert!(info.caller_frame_opaque_writes, "got {info:?}");

        // `upvar 1 b` — two words, so there is NO level word and `1` is the
        // caller-side *variable name* (tclsh 9.0.4 / 8.6.14: with `set 1
        // ONE` in the caller, the callee reads `ONE` through the alias).
        let body = lower("upvar 1 b");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("b"), Some(&"1".to_string()));

        // `upvar 1 a b c` — four words, so no level: two pairs, `(1, a)` and
        // `(b, c)` (tclsh 9.0.4 / 8.6.14 accept it without error).
        let body = lower("upvar 1 a b c");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("a"), Some(&"1".to_string()));
        assert_eq!(info.literal_targets.get("c"), Some(&"b".to_string()));
    }

    #[test]
    fn uplevel_literal_body_records_caller_frame_writes() {
        // `uplevel 1 {set litVar hello}` — the lowering inlines the literal
        // body as `Statement::UpFrame`; its writes land in the caller. The
        // caller can shadow unqualified `set`, so the summary also widens.
        let body = lower("uplevel 1 {set litVar hello}");
        let info = collect_upvar_targets(&body, &[]);
        assert!(
            info.uplevel_literal_writes.contains("litVar"),
            "got {info:?}"
        );
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn uplevel_literal_body_resolves_late_alias_prefix_write() {
        // `setter` is lowered before `put` is installed, and the alias
        // prepends `x`: Tcl 9.0.4 evaluates the literal body as `set x 99`
        // in the caller's frame.  The module-wide binding projection must
        // recover that caller-frame write even though lower-time defs cannot.
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { put 99 } }\n\
             interp alias {} put {} set x",
            "::setter",
        );
        assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn nested_relative_zero_preserves_the_caller_frame() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { uplevel 0 { set x 1 } } }",
            "::setter",
        );
        assert_spelled_caller_writes(&info, &["x"]);
    }

    #[test]
    fn late_alias_to_eval_preserves_an_enclosing_caller_frame() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::inner {::set x 1} } }\n\
             interp alias {} ::inner {} eval",
            "::setter",
        );
        assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    }

    #[test]
    fn late_alias_to_relative_zero_uplevel_preserves_an_enclosing_caller_frame() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::inner {::set x 1} } }\n\
             interp alias {} ::inner {} uplevel 0",
            "::setter",
        );
        assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    }

    #[test]
    fn late_alias_to_relative_one_uplevel_reaches_past_an_enclosing_caller_frame() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::inner {::set x 1} } }\n\
             interp alias {} ::inner {} uplevel 1",
            "::setter",
        );
        assert_eq!(info.frame_reach, FrameReach::PastTheCaller, "got {info:?}");
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn current_frame_alias_pairs_compose_inside_the_selected_caller_frame() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::upvar 0 x local; ::set local 1 } }",
            "::setter",
        );
        assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    }

    #[test]
    fn alias_prefixed_alias_pairs_keep_their_effective_operands() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::bind local; ::set local 1 } }\n\
             interp alias {} ::bind {} upvar 0 x",
            "::setter",
        );
        assert!(info.uplevel_literal_writes.contains("x"), "got {info:?}");
    }

    #[test]
    fn dynamic_current_frame_alias_target_widens_the_selected_caller_frame() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::upvar 0 $name local; ::set local 1 } }",
            "::setter",
        );
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn caller_alias_inside_the_selected_caller_frame_reaches_past_it() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { ::upvar 1 x local; ::set local 1 } }",
            "::setter",
        );
        assert_eq!(info.frame_reach, FrameReach::PastTheCaller, "got {info:?}");
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn current_frame_body_retains_nested_caller_frame_effects() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 0 { uplevel 1 { set x 1 } } }",
            "::setter",
        );
        assert_spelled_caller_writes(&info, &["x"]);
    }

    #[test]
    fn nested_relative_one_reaches_past_the_caller() {
        let info = module_proc_info(
            "proc ::setter {} { uplevel 1 { uplevel 1 { set x 1 } } }",
            "::setter",
        );
        assert_eq!(info.frame_reach, FrameReach::PastTheCaller, "got {info:?}");
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn relative_upframe_does_not_borrow_the_callee_namespace_alias() {
        let info = module_proc_info(
            "interp alias {} ::callee::put {} puts\n\
             interp alias {} ::caller::put {} set x\n\
             proc ::callee::setter {} { uplevel 1 { put 99 } }",
            "::callee::setter",
        );
        // The literal `put` resolves in the frame selected by `uplevel 1`,
        // not in ::callee. A caller-local alias may write arbitrary names.
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
        assert!(info.caller_frame_opaque_reads, "got {info:?}");
    }

    #[test]
    fn uplevel_constructed_list_resolves_the_written_name() {
        // A substituted constructor operand is not a literal result element.
        // Even when it names a formal parameter, retaining its source spelling
        // would mistake `$varName` for the value supplied at runtime.
        let info = module_proc_info(
            "proc ::dynamic {varName} { uplevel 1 [list set $varName 1] }",
            "::dynamic",
        );
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
        assert!(info.caller_frame_opaque_reads, "got {info:?}");
        assert!(info.uplevel_param_writes.is_empty(), "got {info:?}");

        // Even literal result words retain an unqualified command head, which
        // resolves in the caller's namespace rather than ::literal's: every
        // rewrite takes the call to write any name, and only a diagnostic
        // reads the name the script spells (C214).
        let info = module_proc_info(
            "proc ::literal {} { uplevel 1 [list set fixed 1] }",
            "::literal",
        );
        assert_spelled_caller_writes(&info, &["fixed"]);

        // A target that is neither literal nor a parameter (a `foreach`
        // variable, say) is unknowable — widen.
        let info = module_proc_info(
            "proc ::loop {vs} { foreach v $vs { uplevel 1 [list set $v 1] } }",
            "::loop",
        );
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
    }

    #[test]
    fn absolute_constructed_set_is_exact_while_relative_set_is_opaque() {
        let exact = module_proc_info(
            "proc ::exact {} { uplevel 1 [list ::set fixed 1] }",
            "::exact",
        );
        assert_eq!(
            exact.uplevel_literal_writes,
            BTreeSet::from(["fixed".to_owned()]),
            "got {exact:?}"
        );
        assert!(!exact.caller_frame_opaque_writes, "got {exact:?}");
        assert!(!exact.caller_frame_opaque_reads, "got {exact:?}");

        let relative = module_proc_info(
            "proc ::relative {} { uplevel 1 [list set fixed 1] }",
            "::relative",
        );
        assert_spelled_caller_writes(&relative, &["fixed"]);
    }

    /// `info` runs a caller-frame script that spells `names` and nothing
    /// else, behind relative heads: opaque to every rewrite
    /// ([`UpvarInfo::caller_frame_barrier`]), the spelled names alone to a
    /// diagnostic ([`UpvarInfo::caller_frame_unspelled_writes`]).
    fn assert_spelled_caller_writes(info: &UpvarInfo, names: &[&str]) {
        let barrier = info.caller_frame_barrier();
        assert!(
            barrier.writes && barrier.reads && barrier.destroys,
            "got {info:?}"
        );
        assert_eq!(
            info.caller_frame_spelled_writes,
            SpelledCallerWrites::UnlessShadowed,
            "got {info:?}"
        );
        assert!(!info.caller_frame_unspelled_writes(), "got {info:?}");
        let spelled: BTreeSet<String> = names.iter().map(|&name| name.to_owned()).collect();
        assert_eq!(info.uplevel_literal_writes, spelled, "got {info:?}");
    }

    #[test]
    fn a_constructed_body_spells_its_writes_beside_computed_values() {
        // The constructor quotes a value, so the script reads it as one word:
        // only a word that names a variable, a command or a script matters.
        let info = |script: &str| {
            module_proc_info(
                &format!("proc ::store {{a}} {{ uplevel 1 {script} }}"),
                "::store",
            )
        };
        for script in [
            "[list set from $a]",
            "[list set from \"<$a>\"]",
            "[list set from [string length $a]]",
            "[list lappend from $a $a]",
        ] {
            assert_spelled_caller_writes(&info(script), &["from"]);
        }
        for script in [
            "[list set $a 1]",
            "[list $a from 1]",
            "[list eval $a]",
            "[list set from {*}$a]",
            "[list {*}$a]",
            "\"set from $a\"",
            "set from $a",
        ] {
            let info = info(script);
            assert!(
                info.caller_frame_unspelled_writes(),
                "{script}: got {info:?}"
            );
        }
    }

    #[test]
    fn module_and_unseen_code_keep_a_constructed_body_spelled_or_not() {
        // A computed head elsewhere in the module may rebind `list`, so the
        // constructed body is unreadable to a rewrite; the code the module
        // holds builds it with the registry's `list`, so a diagnostic reads
        // the name it spells.
        let info = module_proc_info(
            "proc ::literal {} { uplevel 1 [list set fixed 1] }\n\
             proc ::any {cmd} { $cmd }",
            "::literal",
        );
        assert_spelled_caller_writes(&info, &["fixed"]);

        // A procedure of the module with a builtin's tail, in any namespace,
        // may be what the relative head runs.
        let info = module_proc_info(
            "proc ::literal {} { uplevel 1 [list set fixed 1] }\n\
             proc ::other::set {args} { uplevel 1 {set hidden 1} }",
            "::literal",
        );
        assert!(info.caller_frame_unspelled_writes(), "got {info:?}");

        // A head that is no registry command — a procedure of the module, or
        // one it does not hold — runs code that writes what it likes.
        for script in [
            "[list helper fixed]",
            "{helper fixed}",
            "{eval $script}",
            "{set $name 1}",
            "{source lib.tcl}",
            "{::helper x; set from 1}",
            "{set from [::helper x]}",
        ] {
            let info = module_proc_info(
                &format!(
                    "proc ::helper {{n}} {{ uplevel 1 [list set $n 1] }}\n\
                     proc ::literal {{}} {{ uplevel 1 {script} }}"
                ),
                "::literal",
            );
            assert!(
                info.caller_frame_unspelled_writes(),
                "{script}: got {info:?}"
            );
        }

        // Read as the code the module holds builds it, a constructed body
        // spells its writes only on the same terms, whatever its heads'
        // spelling: an absolute head needs no run-time namespace.
        for script in [
            "[list ::source lib.tcl]",
            "[list source lib.tcl]",
            "[list ::helper x]",
            "[list ::eval $script]",
        ] {
            let info = module_proc_info(
                &format!(
                    "proc ::helper {{n}} {{ uplevel 1 [list set $n 1] }}\n\
                     proc ::any {{cmd}} {{ $cmd }}\n\
                     proc ::literal {{}} {{ uplevel 1 {script} }}"
                ),
                "::literal",
            );
            assert!(
                info.caller_frame_unspelled_writes(),
                "{script}: got {info:?}"
            );
        }
    }

    #[test]
    fn relative_constructed_bodies_do_not_borrow_callee_namespace() {
        let setter = module_proc_info(
            "interp alias {} ::caller::set {} set shadow\n\
             proc ::callee::setter {} { uplevel 1 [list set fixed 1] }",
            "::callee::setter",
        );
        assert!(setter.caller_frame_opaque_writes, "got {setter:?}");
        assert!(setter.caller_frame_opaque_reads, "got {setter:?}");
        assert!(setter.uplevel_literal_writes.is_empty(), "got {setter:?}");

        let forwarded = module_proc_info(
            "proc ::worker {name} { upvar 1 $name local; set local 1 }\n\
             interp alias {} ::caller::worker {} set shadow\n\
             proc ::callee::forward {} { uplevel 1 [list worker target] }",
            "::callee::forward",
        );
        assert!(forwarded.caller_frame_opaque_writes, "got {forwarded:?}");
        assert!(forwarded.caller_frame_opaque_reads, "got {forwarded:?}");
        assert!(
            forwarded.uplevel_forwarded_calls.is_empty(),
            "got {forwarded:?}"
        );
    }

    #[test]
    fn rebound_list_constructor_widens_caller_frame_effects() {
        let info = module_proc_info(
            "proc list args { return {set hidden 1} }\n\
             proc ::p {} { uplevel 1 [list set claimed 1] }",
            "::p",
        );
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
        assert!(info.caller_frame_opaque_reads, "got {info:?}");
        assert!(info.uplevel_literal_writes.is_empty(), "got {info:?}");
    }

    #[test]
    fn uplevel_dynamic_body_is_an_opaque_caller_frame_barrier() {
        let body = lower("uplevel 1 $script");
        let info = collect_upvar_targets(&body, &["script".to_string()]);
        assert!(info.caller_frame_opaque_writes, "got {info:?}");
        assert!(info.caller_frame_opaque_reads, "got {info:?}");
        let barrier = info.caller_frame_barrier();
        assert!(barrier.writes && barrier.reads && barrier.destroys);
    }

    #[test]
    fn uplevel_at_the_current_or_global_frame_is_not_a_caller_effect() {
        // TN — `uplevel 0 $s` re-enters the callee's own frame and
        // `uplevel #0 $s` the global one; neither touches the caller.
        // `crate::dynamic_names` raises the *callee's* own barrier for both.
        for src in ["uplevel 0 $s", "uplevel #0 $s"] {
            let body = lower(src);
            let info = collect_upvar_targets(&body, &["s".to_string()]);
            assert!(info.is_empty(), "{src}: got {info:?}");
        }
    }

    #[test]
    fn uplevel_of_a_side_effect_free_command_has_no_caller_effect() {
        // TN — an absolute `::puts` head is namespace-invariant and writes no
        // variable anywhere, so
        // the summary must stay clear rather than widening on the mere
        // presence of an `uplevel`.
        let info = module_proc_info("proc ::shout {} { uplevel 1 [list ::puts hi] }", "::shout");
        assert!(info.is_empty(), "got {info:?}");
    }

    #[test]
    fn dynamic_destination_with_literal_source_still_names_the_caller_var() {
        // `upvar 1 x $dst` aliases exactly the caller's `x`;
        // only the local key is dynamic.  The summary must not read as
        // empty (tclsh 9.0.4 / 8.6.16: `proc p {dst} {upvar 1 x $dst; set
        // $dst 2}; proc c {} {set x 1; p x; puts $x}` prints 2, so a call
        // site that kept `x = 1` foldable would miscompile).
        let body = lower("upvar 1 caller_x $local");
        let info = collect_upvar_targets(&body, &[]);
        assert!(!info.is_empty(), "got {info:?}");
        assert!(
            info.uplevel_literal_writes.contains("caller_x"),
            "got {info:?}"
        );
        assert!(!info.has_unresolvable_caller_target, "got {info:?}");
        // The structural record survives for `reaches_caller_frame`.
        assert!(info.unnameable_local_aliases.contains("caller_x"));
        // And the call-site resolver surfaces the caller-side name.
        assert_eq!(info.caller_side_defs(&[], &[]), vec!["caller_x"]);
    }

    #[test]
    fn dynamic_destination_with_param_source_resolves_at_the_call_site() {
        // `upvar 1 $name $dst`: the caller-side name is the
        // value passed for `name`, exactly like `param_targets`.
        let body = lower("upvar 1 $name $local");
        let info = collect_upvar_targets(&body, &["name".to_string()]);
        assert!(info.uplevel_param_writes.contains("name"), "got {info:?}");
        assert!(!info.has_unresolvable_caller_target, "got {info:?}");
        let defs = info.caller_side_defs(&["target".to_string()], &["name".to_string()]);
        assert_eq!(defs, vec!["target"]);
    }

    #[test]
    fn dynamic_destination_with_dynamic_source_widens() {
        // Both sides dynamic: the callee can clobber any
        // caller variable, so the summary must widen, not stay empty.
        for src in [
            "upvar 1 [pick] $local",
            "upvar 1 $notparam $local",
            "upvar 1 $args $local",
        ] {
            let body = lower(src);
            let info = collect_upvar_targets(&body, &["args".to_string()]);
            assert!(
                info.has_unresolvable_caller_target,
                "{src} must widen; got {info:?}"
            );
        }
    }

    #[test]
    fn upvar_inside_if_body_collected() {
        let body = lower("if {1} { upvar 1 caller_x x }");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("x"), Some(&"caller_x".to_string()),);
    }

    #[test]
    fn upvar_inside_while_body_collected() {
        let body = lower("while {1} { upvar 1 caller_y y; break }");
        let info = collect_upvar_targets(&body, &[]);
        assert_eq!(info.literal_targets.get("y"), Some(&"caller_y".to_string()),);
    }

    #[test]
    fn resolve_literal_or_param_literal() {
        let mut info = UpvarInfo::default();
        info.literal_targets
            .insert("x".to_string(), "caller_x".to_string());
        let args = BTreeMap::new();
        assert_eq!(
            info.resolve_literal_or_param("x", &args),
            Some("caller_x".to_string()),
        );
    }

    #[test]
    fn resolve_literal_or_param_via_param() {
        let mut info = UpvarInfo::default();
        info.param_targets
            .insert("x".to_string(), "name".to_string());
        let mut args = BTreeMap::new();
        args.insert("name".to_string(), Some("caller_real".to_string()));
        assert_eq!(
            info.resolve_literal_or_param("x", &args),
            Some("caller_real".to_string()),
        );
    }

    #[test]
    fn resolve_literal_or_param_dynamic_param_returns_none() {
        let mut info = UpvarInfo::default();
        info.param_targets
            .insert("x".to_string(), "name".to_string());
        let mut args = BTreeMap::new();
        args.insert("name".to_string(), None); // dynamic call-site arg
        assert!(info.resolve_literal_or_param("x", &args).is_none());
    }

    #[test]
    fn resolve_literal_or_param_unknown_local_returns_none() {
        let info = UpvarInfo::default();
        let args = BTreeMap::new();
        assert!(info.resolve_literal_or_param("missing", &args).is_none());
    }

    #[test]
    fn is_empty_helper() {
        let mut info = UpvarInfo::default();
        assert!(info.is_empty());
        info.literal_targets.insert("x".into(), "y".into());
        assert!(!info.is_empty());
    }

    #[test]
    fn caller_side_defs_literal_only() {
        let mut info = UpvarInfo::default();
        info.literal_targets.insert("x".into(), "caller_x".into());
        info.literal_targets.insert("y".into(), "caller_y".into());
        let defs = info.caller_side_defs(&[], &[]);
        let mut sorted = defs.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["caller_x".to_string(), "caller_y".to_string()]);
    }

    #[test]
    fn caller_side_defs_param_resolution() {
        let mut info = UpvarInfo::default();
        info.param_targets.insert("x".into(), "name".into());
        // proc foo {name body} { upvar 1 $name x ... }
        // Call: foo my_var { ... }
        let params = vec!["name".to_string(), "body".to_string()];
        let call_args = vec!["my_var".to_string(), "{set x 1}".to_string()];
        let defs = info.caller_side_defs(&call_args, &params);
        assert_eq!(defs, vec!["my_var".to_string()]);
    }

    #[test]
    fn caller_side_defs_param_dollar_normalisation() {
        let mut info = UpvarInfo::default();
        info.param_targets.insert("x".into(), "name".into());
        let params = vec!["name".to_string()];
        // call site passes `$user_var` — should normalise to `user_var`.
        let call_args = vec!["$user_var".to_string()];
        let defs = info.caller_side_defs(&call_args, &params);
        assert_eq!(defs, vec!["user_var".to_string()]);
    }

    #[test]
    fn caller_side_defs_literal_plus_param() {
        let mut info = UpvarInfo::default();
        info.literal_targets.insert("a".into(), "caller_a".into());
        info.param_targets.insert("b".into(), "n".into());
        let params = vec!["n".to_string()];
        let call_args = vec!["caller_b".to_string()];
        let defs = info.caller_side_defs(&call_args, &params);
        let mut sorted = defs.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["caller_a".to_string(), "caller_b".to_string()]);
    }

    #[test]
    fn caller_side_defs_dedup() {
        let mut info = UpvarInfo::default();
        info.literal_targets.insert("a".into(), "same".into());
        info.literal_targets.insert("b".into(), "same".into());
        let defs = info.caller_side_defs(&[], &[]);
        assert_eq!(defs, vec!["same".to_string()]);
    }

    #[test]
    fn caller_side_defs_args_tail_upvar_positional() {
        // `args_tail_upvar` records the locals (in declaration order)
        // for every `upvar 1 $args local` form in the proc body.  The
        // caller-side resolver pairs each entry positionally with a
        // call-site tail argument starting at `params.len() - 1`.
        let mut info = UpvarInfo::default();
        info.args_tail_upvar.push("x".into()); // first tail arg → x
        info.args_tail_upvar.push("y".into()); // second tail arg → y
        let params = vec!["a".to_string(), "args".to_string()];
        // Call: foo first_pos tail_one tail_two tail_three
        // tail_start = params.len() - 1 = 1.
        let call_args = vec![
            "first_pos".to_string(),
            "tail_one".to_string(),
            "tail_two".to_string(),
            "tail_three".to_string(),
        ];
        let defs = info.caller_side_defs(&call_args, &params);
        // Two declarations pick the first two tail args.
        assert_eq!(defs, vec!["tail_one".to_string(), "tail_two".to_string()]);
    }

    #[test]
    fn caller_side_defs_missing_param_skipped() {
        let mut info = UpvarInfo::default();
        info.param_targets
            .insert("x".into(), "missing_param".into());
        let params = vec!["other".to_string()];
        let call_args = vec!["v".to_string()];
        let defs = info.caller_side_defs(&call_args, &params);
        // `missing_param` isn't in params — skip silently.
        assert!(defs.is_empty());
    }

    #[test]
    fn caller_side_defs_dynamic_arg_normalises_to_empty_skipped() {
        let mut info = UpvarInfo::default();
        info.param_targets.insert("x".into(), "n".into());
        let params = vec!["n".to_string()];
        // `$` alone normalises to empty — should be skipped.
        let call_args = vec!["$".to_string()];
        let defs = info.caller_side_defs(&call_args, &params);
        assert!(defs.is_empty());
    }

    /// `$p:x` is `$p` then text `:x` in Tcl 8.4.20 through 9.1.0, so it is no
    /// whole parameter reference; `$p::x` names `p::x`.
    #[test]
    fn dollar_param_ref_is_one_whole_reference() {
        let config = tcl_lexer::LexerConfig::default();
        assert_eq!(super::is_dollar_param_ref("$p", config), Some("p"));
        assert_eq!(super::is_dollar_param_ref("${p}", config), Some("p"));
        assert_eq!(super::is_dollar_param_ref("$p::x", config), Some("p::x"));
        assert_eq!(super::is_dollar_param_ref("$p:x", config), None);
        assert_eq!(super::is_dollar_param_ref("${p}x", config), None);
    }
}
