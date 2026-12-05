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

//! Hook type definitions for compiler integration.
//!
//! Hooks let command-specific specialisation slot into lowering and
//! codegen without baking command names into the compiler. The
//! registry stores a typed identifier on each [`crate::CommandSpec`]
//! / [`crate::SubCommand`]; the compiler maps that identifier to its
//! algorithm. Identifiers are exhaustive enums so a new compiler
//! pass cannot accidentally accept an arbitrary integer.
//!
//! The lowering, codegen and inline-codegen identifiers are owned by
//! `tcl-native-model`, which both the specs and the engines read; they are
//! re-exported here at their registry paths.

pub use tcl_native_model::hooks::{CodegenHookId, InlineCodegenHookId, LoweringHookId};
pub(crate) use tcl_native_model::source_catalogue_enum;

source_catalogue_enum! {
/// Typed identifier for an analyser per-command handler family.
///
/// The analyser's central dispatch
/// (`tcl_diagnostics::analyser` — `dispatch_command_handlers`) used to
/// chain ~28 `handle_*` methods, each re-checking the command-name
/// literal it owned.  The registry now stamps which handler family
/// owns a command form — a subcommand-level stamp (`namespace eval`
/// vs `namespace import`, `dict for` vs `dict update`) overrides the
/// command level, exactly like [`InlineCodegenHookId`] — and the
/// dispatcher performs one typed `match` on the resolved hook.  The
/// compiler keeps the handler implementations and their *shape*
/// guards (arity, braced-body, literalness); the registry keeps only
/// the catalogue.  A new variant gives the analyser a deliberate
/// compile-time match-exhaustion error until its arm is wired up.
///
/// Resolution matches the retired guards exactly: the head must be
/// the spec's own spelling (a `::`-qualified head resolves no hook,
/// as the literal guards never matched one) and a subcommand word
/// must match its `SubCommand` name exactly (no prefix abbreviation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AnalyserHookId {
    /// `proc name params body` — records the proc and walks its body
    /// in a fresh proc scope.
    Proc => (0, "proc"),
    /// `tcl::OptProc name optlist body` — the Tcl `opt` package's
    /// automatic-option-parsing proc definer (`uplevel 1 [list ::proc
    /// $name args ...]`, so the real Tcl-level formal is the single
    /// literal word `args`; `optlist`'s own descriptor names are bound as
    /// locals in the body instead of being treated as a normal formal
    /// parameter list).  Records the proc the same last-definition-wins
    /// way a literal `proc` does — a real corpus idiom (`tk/library/
    /// safetk.tcl`) declares a throwaway 0-arg literal `proc` stub, then
    /// unconditionally redefines it this way.
    OptProc => (1, "argparse-style proc"),
    /// `apply {{params} body ?ns?} ?arg ...?` — models the lambda like
    /// a `proc` (params bind in a fresh scope; element 1 is the body).
    Apply => (2, "apply"),
    /// `uplevel #0 script` — the global-frame form opens an uplevel
    /// scope; every other `uplevel` shape falls through to the generic
    /// body recursion.
    Uplevel => (3, "uplevel"),
    /// `namespace eval ns ?body?` — opens a namespace child scope
    /// (stamped on `namespace`'s `eval` subcommand).
    NamespaceEval => (4, "namespace eval"),
    /// `namespace ensemble create ?options?` — records the enclosing
    /// namespace (and an explicit `-command` name) as an ensemble.
    NamespaceEnsemble => (5, "namespace ensemble"),
    /// `namespace import ?-force? pattern ...` — records literal
    /// import patterns; a dynamic pattern flips the dynamic-providers
    /// flag.
    NamespaceImport => (6, "namespace import"),
    /// `namespace export ?-clear? pattern ...` — records which command
    /// names the declaring namespace exposes; `-clear` resets the
    /// namespace's previously recorded patterns first. Gates whether a
    /// bareword call reached only through a wildcard `namespace import
    /// NS::*` may resolve to a command in `NS`: Tcl
    /// only imports names a source namespace actually exported
    /// (`Tcl_Export`, `tclNamesp.c`), so an unexported sibling command
    /// must stay unresolved through the import.
    NamespaceExport => (7, "namespace export"),
    /// `namespace forget ?pattern ...?` — records the removal of an
    /// imported alias. The counterpart of [`Self::NamespaceImport`]: an
    /// import edge has a lifecycle, and `namespace forget` ends it, so a
    /// bare call after the forget raises `invalid command name`
    /// (oracle tclsh 8.6.14 / 9.0.4). Recorded as an ordered event
    /// beside `namespace export`'s `-clear` tombstones.
    NamespaceForget => (8, "namespace forget"),
    /// `namespace path {ns ...}` — records the namespace's
    /// command-resolution search path.
    NamespacePath => (9, "namespace path"),
    /// `namespace unknown handler` — installing a handler makes
    /// command resolution unknowable (dynamic providers).
    NamespaceUnknown => (10, "namespace unknown"),
    /// `foreach varList list ?varList list ...? body` — defines the
    /// loop variables and walks the body.  Also stamped on the EDA
    /// `foreach_in_collection` (same shape).
    Foreach => (11, "foreach"),
    /// `switch ?options? string ?pattern body ...?` — walks each arm
    /// body and records `-regexp` patterns.
    Switch => (12, "switch"),
    /// `catch script ?resultVar? ?optionsVar?` — walks the guarded
    /// body and defines the result / options variables.
    Catch => (13, "catch"),
    /// `dict with dictVar body` — binds the keys of a
    /// constant-propagated dict value (stamped on `dict`'s `with`
    /// subcommand).
    DictWith => (14, "dict with"),
    /// `interp alias {} name {} target ?arg ...?` — records (or, in
    /// the four-word form, deletes) a current-interpreter alias
    /// (stamped on `interp`'s `alias` subcommand).
    InterpAlias => (15, "interp alias"),
    /// `interp eval path script` — evaluates the script in a *child*
    /// interpreter (a separate command/variable space).  The analyser opens
    /// an isolated scope so the child's `proc`/`var` definitions and calls do
    /// not merge into the parent namespace (stamped on `interp`'s `eval`
    /// subcommand).
    InterpEval => (16, "interp eval"),
    /// `interp create ?-safe? ?--? ?path?` — records the interpreter's
    /// existence and safe state in the analyser's interpreter-domain map
    /// (stamped on `interp`'s `create` subcommand).  A safe child's
    /// evaluation contexts hide every [`crate::Traits::SAFE_INTERP_HIDDEN`]
    /// command.
    InterpCreate => (17, "interp create"),
    /// `interp delete ?path ...?` — removes the recorded interpreter
    /// state (stamped on `interp`'s `delete` subcommand).
    InterpDelete => (18, "interp delete"),
    /// `interp hide path cmdName ?hiddenName?` — marks the command
    /// hidden in the target interpreter's domain (stamped on `interp`'s
    /// `hide` subcommand).
    InterpHide => (19, "interp hide"),
    /// `interp expose path hiddenName ?newName?` — re-exposes a hidden
    /// command in the target interpreter's domain (stamped on `interp`'s
    /// `expose` subcommand).
    InterpExpose => (20, "interp expose"),
    /// `rename oldName newName` — records a static rename / deletion;
    /// a dynamic operand reports back so the caller can widen the
    /// dynamic-providers flag.
    Rename => (21, "rename"),
    /// `oo::define class ?script | member args?` — extends a recorded
    /// class from the definition script or inline member form.
    OoDefine => (22, "oo::define"),
    /// `oo::objdefine object ...` — records the object variable so
    /// per-instance method extensions suppress unknown-method noise.
    OoObjdefine => (23, "oo::objdefine"),
    /// `package require ?-exact? name ?version?` — records the
    /// dependency (stamped on `package`'s `require` subcommand).
    PackageRequire => (24, "package require"),
    /// `package provide name ?version?` — records the provided
    /// package (stamped on `package`'s `provide` subcommand).
    PackageProvide => (25, "package provide"),
    /// `package ifneeded name version ?script?` — records that this
    /// document registers a *load script* for the named package
    /// (stamped on `package`'s `ifneeded` subcommand).
    ///
    /// The script body is arbitrary and runs later, in the global
    /// namespace, when some `package require` needs it — so its
    /// presence is what tells a package-derived load order that the
    /// mapping from require-site to the statements that actually run
    /// is *not* static.
    PackageIfneeded => (26, "package ifneeded"),
    /// `package prefer ?latest|stable?` — records the interpreter's
    /// version-selection mode change (stamped on `package`'s `prefer`
    /// subcommand), which decides whether a later `package require`
    /// takes the highest acceptable version or the highest acceptable
    /// *stable* one.
    PackagePrefer => (27, "package prefer"),
    /// `source fileName`, `source -encoding enc fileName`, or Tcl 9's
    /// `source -nopkg fileName` — records the source target.
    Source => (28, "source"),
    /// `regexp` / `regsub` — records literal / constant-propagated
    /// pattern arguments for highlighting.
    RegexPatternCapture => (29, "regexp capture binding"),
    /// `load libFile ?prefix? ?interp?` — brings a shared library's
    /// commands in at runtime: flips the dynamic-providers flag.
    Load => (30, "load"),
    /// A module-path addition exposes candidate roots for package navigation.
    ModulePathAdd => (31, "Tcl module path addition"),
}
}

/// Compile-time constant folder.
///
/// Given resolved constant argument strings, returns the computed
/// result string or `None` if the fold cannot be performed (e.g.
/// arguments are not constant, or the operation is not supported).
pub type ConstFoldFn = fn(args: &[&str]) -> Option<String>;

// `TclVersion` moved to the foundational `tcl-dialect` crate
// (dialect-profile-model.md §3) so behaviour consumers below the registry
// share it; re-exported here for backwards compatibility and the prelude.
pub use tcl_dialect::TclVersion;

/// A Tcl-version-aware constant folder.  `version` is `None` when the target
/// dialect doesn't name a specific Tcl release, in which case the fold must
/// return only the dialect-invariant result every version agrees on (or
/// `None`).  Used for commands whose compile-time value depends on the Tcl
/// version (`string is`, `format`, `scan`).
pub type VersionedConstFoldFn = fn(args: &[&str], version: Option<TclVersion>) -> Option<String>;

source_catalogue_enum! {
/// Typed identifier for a command whose return type depends on the call.
///
/// [`crate::CommandSpec::return_type`] is one fact per command, which is right
/// only while the result shape holds still. Several core commands hand back a
/// different *kind* of value depending on how they were called: `regexp`
/// counts matches but `regexp -inline` returns the matched substrings
/// instead, `regsub` returns a replacement count until its `varName` is
/// omitted and it returns the substituted string instead. Typing every call by the
/// command's usual result makes the compiler confidently wrong about the
/// others: iterating a `regexp -all -inline` result once drew a
/// shimmer warning saying the list "has int intrep".
///
/// The spec names the algorithm; [`crate::return_type`] keeps it. That split
/// is what lets the rule be a real program — `lsearch` has to know that
/// `-inline` dominates `-subindices`, which no table of switch/type pairs
/// expresses — while the spec stays declarative data a `.tclspec` pack can
/// author by name. A new variant gives the dispatcher a deliberate
/// match-exhaustion error until its arm is written.
///
/// An algorithm names a type only where the intrep is *guaranteed* and
/// answers "unknown" otherwise, so several forms below type as unknown even
/// though their documented result is a list — [`crate::return_type`] has the
/// three reasons and the tclsh evidence for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReturnTypeHookId {
    /// `regexp ?switches? exp string ?matchVar ...?` — `-about` skips matching
    /// altogether and returns a guaranteed two-element
    /// `{subexpressionCount propertyList}`. `-inline` returns the matched
    /// substrings, which is a list only once something matches, so it types as
    /// unknown rather than as the flag. Otherwise the 0/1 match flag, or the
    /// match count under `-all`.
    Regexp => (0, "regexp -inline / -about"),
    /// `lsearch ?options? list pattern` — `-all` and `-inline` both type as
    /// unknown, for different reasons: `-all` builds a list only once it
    /// matches, and a bare `-inline` returns one element straight out of the
    /// source list, so its intrep is the caller's. `-subindices` turns a plain
    /// index into the full index path, which *is* a guaranteed list (the
    /// no-match answer is `-1 0`); otherwise an index.
    Lsearch => (1, "lsearch -all / -inline / -subindices"),
    /// `regsub ?switches? exp string subSpec ?varName?` — the substituted
    /// string when `varName` is omitted, the replacement count when it is not.
    Regsub => (2, "regsub with or without varName"),
    /// `scan string format ?varName ...?` — the variable-writing form returns
    /// the conversion count. The inline (no-`varName`) form yields the
    /// converted values, a list only once something converts, so it types as
    /// unknown.
    Scan => (3, "scan inline or variable-writing"),
    /// `pid ?fileId?` — bare `pid` is this process's id. The `fileId` form
    /// yields the pipeline's process ids, but answers a pure string on a
    /// channel that is not a pipeline, so it types as unknown.
    Pid => (4, "pid with or without fileId"),
}
}

/// Argument type hint for a specific argument position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArgTypeHint {
    /// Expected Tcl internal representation type.
    pub expected: Option<crate::types::TclType>,
    /// Whether converting to this type destroys a previous intrep (shimmer).
    pub shimmers: bool,
    /// Current intreps the operation reads directly, without installing
    /// [`Self::expected`] — no shimmer happens for an operand already in one
    /// of these representations even though it differs from `expected`.
    /// E.g. `string length`/`index`/`range` have a pure-byte-array fast path
    /// (`Tcl_GetCharLength` short-circuits before `SetStringFromAny`;
    /// tclsh-verified the intrep survives), so their string argument is
    /// `expected: String, shimmers: true, transparent_from: &[ByteArray]`.
    pub transparent_from: &'static [crate::types::TclType],
}
