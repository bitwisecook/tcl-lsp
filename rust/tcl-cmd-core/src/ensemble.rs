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

//! Ensemble option tables, subcommand resolution, and the ensemble-flavoured
//! `must be …` enumeration — the shared owner both runtimes resolve
//! `namespace ensemble` and ensemble dispatch through (`tclEnsemble.c`).
//!
//! Three facts C keeps in one file, shared here rather than duplicated by
//! each runtime:
//!
//! - the **option tables**. `namespace ensemble create` and `namespace
//!   ensemble configure` do **not** share a table: `create` has `-command`
//!   and no `-namespace`, `configure` has `-namespace` (read-only) and no
//!   `-command` (`ensembleCreateOptions` / `ensembleConfigOptions`,
//!   `tclEnsemble.c:57-71`). Both are resolved with `Tcl_GetIndexFromObj`
//!   flags `0`, so every option abbreviates.
//! - the **subcommand scan**. `NsEnsembleImplementationCmd`
//!   (`tclEnsemble.c:1772-1852`) tries the exact name first and then, unless
//!   `-prefixes 0`, a unique prefix — [`prefix::scan`]'s rule with one
//!   documented divergence, see [`resolve_subcommand`].
//! - the **enumeration wording**. C's ensemble error builder writes a comma
//!   before `or` even for two entries (`bar, or baz`), unlike
//!   `Tcl_GetIndexFromObj`'s `a or b` — [`subcommand_choices`].

use std::cell::{Cell, RefCell};
use std::ops::Range;

use tcl_syntax::naming::{qualifier_segments, without_leading_colons};

use crate::error::CmdError;
use crate::prefix::{OptionTable, Resolution};

/// The stable command-token state behind a `namespace ensemble` command.
///
/// C Tcl attaches an [`EnsembleConfig`](https://www.tcl-lang.org/man/tcl9.0/TclLib/Ensemble.htm)
/// to a `Command` token, not to the command's current table name.  The token
/// survives reconfiguration, rename, and imported invocation; deletion marks
/// that same token dead even when an unknown-handler callback still holds it.
/// Both Rust runtimes use this owner so those lifecycle rules cannot drift.
#[derive(Debug)]
pub struct EnsembleToken<C, N> {
    config: RefCell<std::rc::Rc<C>>,
    name: RefCell<N>,
    dead: Cell<bool>,
    configuration_retired: Cell<bool>,
    compiler_hook: Cell<tcl_runtime_api::native_compilation::NativeCompilerHookPresence>,
    retire_configuration: Option<fn(&C, Option<&C>)>,
}

impl<C, N> EnsembleToken<C, N> {
    /// Create a live token with its initial configuration and fully-qualified
    /// command name.
    pub fn new(config: C, name: N) -> Self {
        Self::with_compiler_hook(
            config,
            name,
            tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
        )
    }

    /// Publish the compiler attachment selected by the native token owner.
    /// The attachment is independent of the mutable dispatch configuration.
    pub fn with_compiler_hook(
        config: C,
        name: N,
        compiler_hook: tcl_runtime_api::native_compilation::NativeCompilerHookPresence,
    ) -> Self {
        Self {
            config: RefCell::new(std::rc::Rc::new(config)),
            name: RefCell::new(name),
            dead: Cell::new(false),
            configuration_retired: Cell::new(false),
            compiler_hook: Cell::new(compiler_hook),
            retire_configuration: None,
        }
    }

    /// Attach an actual object-owner retirement operation. Configuration
    /// snapshots remain metadata; replacement and deletion retire native roles
    /// outside the token's configuration borrow.
    pub fn with_configuration_retirement(
        config: C,
        name: N,
        compiler_hook: tcl_runtime_api::native_compilation::NativeCompilerHookPresence,
        retire: fn(&C, Option<&C>),
    ) -> Self {
        let mut token = Self::with_compiler_hook(config, name, compiler_hook);
        token.retire_configuration = Some(retire);
        token
    }

    /// The command token's raw compiler attachment.
    #[must_use]
    pub fn compiler_hook(&self) -> tcl_runtime_api::native_compilation::NativeCompilerHookPresence {
        self.compiler_hook.get()
    }

    /// Change the attachment at the native configuration owner. Callers retain
    /// responsibility for publishing the corresponding native compiler epoch.
    pub fn set_compiler_hook(
        &self,
        hook: tcl_runtime_api::native_compilation::NativeCompilerHookPresence,
    ) {
        self.compiler_hook.set(hook);
    }

    /// Replace the live configuration in place, preserving command identity.
    pub fn configure(&self, config: C)
    where
        C: Clone,
    {
        let previous = self.config.replace(std::rc::Rc::new(config));
        if let Some(retire) = self.retire_configuration {
            let current = self.config_shared();
            retire(&previous, Some(&current));
        }
    }

    /// Move the command token to its new fully-qualified name.
    pub fn rename(&self, name: N) {
        *self.name.borrow_mut() = name;
    }

    /// Mark the command token deleted. This is deliberately irreversible: a
    /// new ensemble created at the same name receives a different token.
    pub fn mark_deleted(&self)
    where
        C: Clone,
    {
        self.dead.set(true);
        if !self.configuration_retired.replace(true)
            && let Some(retire) = self.retire_configuration
        {
            retire(&self.config_shared(), None);
        }
    }

    /// Withdraw dispatch identity while the namespace table is mutably borrowed.
    /// The enclosing native operation must call `mark_deleted` after releasing
    /// that borrow to retire actual object roles before returning to Tcl.
    pub fn mark_deleted_deferred(&self) {
        self.dead.set(true);
    }

    /// Whether the command token was deleted while an invocation retained it.
    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.dead.get()
    }

    /// Read the live configuration without copying it. The query must not
    /// dispatch or reconfigure this token; use [`Self::config`] to snapshot.
    pub fn with_config<R>(&self, query: impl FnOnce(&C) -> R) -> R {
        query(&self.config.borrow())
    }

    /// Share the current configuration without copying it. A later
    /// reconfiguration replaces the token's configuration and leaves this
    /// snapshot unchanged, as [`Self::config`]'s copy is.
    #[must_use]
    pub fn config_shared(&self) -> std::rc::Rc<C> {
        std::rc::Rc::clone(&self.config.borrow())
    }
}

impl<C, N> Drop for EnsembleToken<C, N> {
    fn drop(&mut self) {
        if !self.configuration_retired.get()
            && let Some(retire) = self.retire_configuration
        {
            retire(&**self.config.get_mut(), None);
        }
    }
}

/// One genuine native object role, independent of its metadata query handles.
/// Cloning this handle does not clone the native object or add a native reference.
#[derive(Debug)]
pub struct EnsembleObjectRole<T>(std::rc::Rc<RefCell<Option<T>>>);

impl<T> Clone for EnsembleObjectRole<T> {
    fn clone(&self) -> Self {
        Self(std::rc::Rc::clone(&self.0))
    }
}

impl<T> EnsembleObjectRole<T> {
    /// Install the actual owning role supplied by the runtime object producer.
    pub fn new(original: T) -> Self {
        Self(std::rc::Rc::new(RefCell::new(Some(original))))
    }

    /// Inspect an installed original without adding native ownership. The
    /// callback must not dispatch or mutate this role.
    pub fn inspect<R>(&self, query: impl FnOnce(&T) -> R) -> Option<R> {
        self.0.borrow().as_ref().map(query)
    }

    /// Whether two metadata handles describe the same actual owning role.
    #[must_use]
    pub fn same_role(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }

    /// Retire the actual role even if metadata handles remain. Native object
    /// cleanup runs after releasing the role's mutable borrow.
    pub fn retire(&self) {
        let retired = self.0.borrow_mut().take();
        drop(retired);
    }
}

impl<C: Clone, N> EnsembleToken<C, N> {
    /// Snapshot the current configuration without holding a borrow across a
    /// callback that may reconfigure the token.
    #[must_use]
    pub fn config(&self) -> C {
        C::clone(&self.config.borrow())
    }
}

impl<C, N: Clone> EnsembleToken<C, N> {
    /// The token's current fully-qualified name. Imported spellings do not
    /// change it; renaming the source command does.
    #[must_use]
    pub fn name(&self) -> N {
        self.name.borrow().clone()
    }
}

/// Exact Tcl error raised when an ensemble unknown handler deletes the active
/// command token before returning successfully (`EnsembleUnknownCallback`).
pub const UNKNOWN_DELETED_MESSAGE: &str = "unknown subcommand handler deleted its ensemble";

/// Tcl list form of the corresponding `-errorcode`.
pub const UNKNOWN_DELETED_ERROR_CODE: &str = "TCL ENSEMBLE UNKNOWN_DELETED";

/// Word positions for one ensemble invocation.
///
/// `leading_words` is zero for an argv that omits the command word and one for
/// Tcl's ordinary objv layout. Keeping this calculation in the shared ensemble
/// owner prevents the runtimes from disagreeing about which words are
/// `-parameters`, the subcommand, and the subcommand arguments after an
/// `-unknown` callback changes the parameter list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvocationLayout {
    /// The values supplied for `-parameters`.
    pub parameters: Range<usize>,
    /// The subcommand word.
    pub subcommand: usize,
    /// First word forwarded after the subcommand.
    pub arguments: usize,
}

/// Resolve the word layout for an ensemble invocation.
///
/// Returns `None` when the invocation has no subcommand after its parameter
/// words. Callers must recompute the layout from the token's live configuration
/// after an `-unknown` callback because Tcl permits that callback to change
/// `-parameters` before returning a replacement prefix.
#[must_use]
pub fn invocation_layout(
    word_count: usize,
    leading_words: usize,
    parameter_count: usize,
) -> Option<InvocationLayout> {
    let subcommand = leading_words.checked_add(parameter_count)?;
    (subcommand < word_count).then_some(InvocationLayout {
        parameters: leading_words..subcommand,
        subcommand,
        arguments: subcommand + 1,
    })
}

/// `namespace ensemble`'s own subcommand table (`ensembleSubcommands`,
/// `tclEnsemble.c:50`) — resolved with flags `0`, so `namespace ensemble cr`
/// is `create` and the miss reads `bad subcommand "…": must be …`.
pub const SUBCOMMANDS: OptionTable<'static> =
    OptionTable::abbreviating("subcommand", &["configure", "create", "exists"]);

/// `namespace ensemble create`'s option table (`ensembleCreateOptions`,
/// `tclEnsemble.c:57-60`) — note it has **no** `-namespace`: an ensemble is
/// always created over the namespace the command runs in.
pub const CREATE_OPTIONS: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    &[
        "-command",
        "-map",
        "-parameters",
        "-prefixes",
        "-subcommands",
        "-unknown",
    ],
);

/// `namespace ensemble configure`'s option table (`ensembleConfigOptions`,
/// `tclEnsemble.c:66-69`) — `-namespace` is readable but rejected as a
/// *write* with `option -namespace is read-only`, and there is no `-command`.
pub const CONFIG_OPTIONS: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    &[
        "-map",
        "-namespace",
        "-parameters",
        "-prefixes",
        "-subcommands",
        "-unknown",
    ],
);

/// Tcl 8.5's create table, before ensemble parameters were introduced.
pub const CREATE_OPTIONS_85: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    &["-command", "-map", "-prefixes", "-subcommands", "-unknown"],
);

/// Tcl 8.5's configure table, preserving native index-cache geometry.
pub const CONFIG_OPTIONS_85: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    &[
        "-map",
        "-namespace",
        "-prefixes",
        "-subcommands",
        "-unknown",
    ],
);

/// The options `namespace ensemble create` and `configure` have in common —
/// everything that lands in the ensemble's stored configuration. `-command`
/// (create-only, it names the command rather than configuring it) and
/// `-namespace` (configure-only, and read-only there) are the two that do not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedOption {
    /// `-map dict`
    Map,
    /// `-parameters list`
    Parameters,
    /// `-prefixes boolean`
    Prefixes,
    /// `-subcommands list`
    Subcommands,
    /// `-unknown prefix`
    Unknown,
}

/// Enforce C's invariant that every ensemble `-map` implementation is a
/// non-empty command-prefix list. Callers parse and canonicalise their dict
/// through the shared value seam (or a byte-native dict representation), then
/// hand the resulting entries here before storing them.
///
/// # Errors
/// `ensemble subcommand implementations must be non-empty lists` when any
/// target prefix is empty.
pub fn validate_map_targets<K, V>(map: &[(K, Vec<V>)]) -> Result<(), crate::CmdError> {
    if map.iter().any(|(_, prefix)| prefix.is_empty()) {
        Err(crate::CmdError::new(
            "ensemble subcommand implementations must be non-empty lists",
        ))
    } else {
        Ok(())
    }
}

/// A resolved `namespace ensemble create` option (the index into
/// [`CREATE_OPTIONS`], named).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateOption {
    /// `-command name`
    Command,
    /// `-map dict`
    Map,
    /// `-parameters list`
    Parameters,
    /// `-prefixes boolean`
    Prefixes,
    /// `-subcommands list`
    Subcommands,
    /// `-unknown prefix`
    Unknown,
}

impl CreateOption {
    /// Resolve one create-option word (abbreviations included), or the C miss
    /// (`bad option "-x": must be …`, `TCL LOOKUP INDEX option -x`).
    ///
    /// # Errors
    /// `Tcl_GetIndexFromObj`'s bad/ambiguous option error.
    pub fn resolve(word: &[u8]) -> Result<Self, CmdError> {
        Ok(Self::from_index(CREATE_OPTIONS.index_of_cmd(word)?))
    }

    /// Map an index reached by the original-object getter over this declaration.
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Command,
            1 => Self::Map,
            2 => Self::Parameters,
            3 => Self::Prefixes,
            4 => Self::Subcommands,
            _ => Self::Unknown,
        }
    }

    /// The shared configuration option this is, or `None` for `-command`,
    /// which names the ensemble command rather than configuring it.
    #[must_use]
    pub const fn shared(self) -> Option<SharedOption> {
        match self {
            Self::Command => None,
            Self::Map => Some(SharedOption::Map),
            Self::Parameters => Some(SharedOption::Parameters),
            Self::Prefixes => Some(SharedOption::Prefixes),
            Self::Subcommands => Some(SharedOption::Subcommands),
            Self::Unknown => Some(SharedOption::Unknown),
        }
    }
}

/// A resolved `namespace ensemble configure` option (the index into
/// [`CONFIG_OPTIONS`], named).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigOption {
    /// `-map dict`
    Map,
    /// `-namespace` — readable only.
    Namespace,
    /// `-parameters list`
    Parameters,
    /// `-prefixes boolean`
    Prefixes,
    /// `-subcommands list`
    Subcommands,
    /// `-unknown prefix`
    Unknown,
}

impl ConfigOption {
    /// Resolve one configure-option word (abbreviations included), or the C
    /// miss.
    ///
    /// # Errors
    /// `Tcl_GetIndexFromObj`'s bad/ambiguous option error.
    pub fn resolve(word: &[u8]) -> Result<Self, CmdError> {
        Ok(Self::from_index(CONFIG_OPTIONS.index_of_cmd(word)?))
    }

    /// Map an index reached by the original-object getter over this declaration.
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Map,
            1 => Self::Namespace,
            2 => Self::Parameters,
            3 => Self::Prefixes,
            4 => Self::Subcommands,
            _ => Self::Unknown,
        }
    }

    /// The shared configuration option this is, or `None` for `-namespace`,
    /// which C rejects as a *write* (`option -namespace is read-only`).
    #[must_use]
    pub const fn shared(self) -> Option<SharedOption> {
        match self {
            Self::Namespace => None,
            Self::Map => Some(SharedOption::Map),
            Self::Parameters => Some(SharedOption::Parameters),
            Self::Prefixes => Some(SharedOption::Prefixes),
            Self::Subcommands => Some(SharedOption::Subcommands),
            Self::Unknown => Some(SharedOption::Unknown),
        }
    }

    /// The canonical spelling, for the `configure` query result's key order.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Map => "-map",
            Self::Namespace => "-namespace",
            Self::Parameters => "-parameters",
            Self::Prefixes => "-prefixes",
            Self::Subcommands => "-subcommands",
            Self::Unknown => "-unknown",
        }
    }

    /// Every configure option, in C's table (and query-dict) order.
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::Map,
            Self::Namespace,
            Self::Parameters,
            Self::Prefixes,
            Self::Subcommands,
            Self::Unknown,
        ]
    }
}

/// Resolve an ensemble subcommand word against the (sorted) subcommand set:
/// the index of the matched entry, or `None` for unknown/ambiguous.
///
/// This is [`prefix::scan`](crate::prefix::scan)'s exact-then-unique-prefix
/// rule with the one place `NsEnsembleImplementationCmd` differs from
/// `Tcl_GetIndexFromObjStruct`: the **empty word**. `Tcl_GetIndexFromObj`
/// forces the error path for an empty key, but the ensemble scan is a
/// `strncmp` over the word's length, so an empty subcommand prefixes every
/// entry and *resolves* against a one-entry table (tclsh 8.6.16/9.0.4:
/// an ensemble with the single subcommand `go` runs `go` for `$ens {}`).
#[must_use]
pub fn resolve_subcommand<T: AsRef<[u8]>>(subs: &[T], sub: &[u8], prefixes: bool) -> Option<usize> {
    if let Some(i) = subs.iter().position(|s| s.as_ref() == sub) {
        return Some(i); // the exact-name hash probe C does first
    }
    if !prefixes {
        return None;
    }
    if sub.is_empty() {
        // C's `strncmp(sub, entry, 0) == 0` matches every entry.
        return (subs.len() == 1).then_some(0);
    }
    match crate::prefix::scan(subs, sub, false) {
        Resolution::Exact(i) | Resolution::UniquePrefix(i) => Some(i),
        Resolution::Ambiguous | Resolution::NoMatch => None,
    }
}

/// The ensemble `must be …` clause. C's ensemble error builder joins with
/// `", "` and prefixes the last entry with `or `, so **two** entries render
/// as `bar, or baz` — unlike [`prefix::choice_list`](crate::prefix::choice_list),
/// which follows `Tcl_GetIndexFromObj`'s `bar or baz`. This is the one
/// documented ensemble wording exception in the shared-utility contract; it
/// lives here so neither runtime re-derives it.
#[must_use]
pub fn subcommand_choices<T: AsRef<[u8]>>(subs: &[T]) -> Vec<u8> {
    let mut out = Vec::new();
    let last = subs.len().saturating_sub(1);
    for (i, s) in subs.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b", ");
            if i == last {
                out.extend_from_slice(b"or ");
            }
        }
        out.extend_from_slice(s.as_ref());
    }
    out
}

/// The full ensemble dispatch miss message for `sub` against `subs`
/// (`NsEnsembleImplementationCmd`, `tclEnsemble.c:1941-1966`):
///
/// - an ensemble whose namespace exports nothing at all gets
///   `unknown subcommand "x": namespace ::ns does not export any commands`
///   (`ns_fqn` supplies `::ns`);
/// - otherwise `unknown or ambiguous subcommand "x": must be …` when
///   `-prefixes` is on, and `unknown subcommand "x": must be …` when it is
///   off (an exact-only ensemble can never be *ambiguous*).
#[must_use]
pub fn unknown_subcommand_message<T: AsRef<[u8]>>(
    subs: &[T],
    sub: &[u8],
    prefixes: bool,
    ns_fqn: &[u8],
) -> Vec<u8> {
    if subs.is_empty() {
        let mut m = b"unknown subcommand \"".to_vec();
        m.extend_from_slice(sub);
        m.extend_from_slice(b"\": namespace ");
        m.extend_from_slice(ns_fqn);
        m.extend_from_slice(b" does not export any commands");
        return m;
    }
    let mut m = if prefixes {
        b"unknown or ambiguous subcommand \"".to_vec()
    } else {
        b"unknown subcommand \"".to_vec()
    };
    m.extend_from_slice(sub);
    m.extend_from_slice(b"\": must be ");
    m.extend_from_slice(&subcommand_choices(subs));
    m
}

/// Resolve the subcommand of a command that dispatches its own ensemble.
///
/// # Errors
/// The command has no subcommand, or its subcommand is unknown or ambiguous.
pub fn select_subcommand(
    command: &str,
    subcommands: &[&'static str],
    word: Option<&str>,
) -> Result<&'static str, CmdError> {
    let word =
        word.ok_or_else(|| CmdError::wrong_args(&format!("{command} subcommand ?arg ...?")))?;
    resolve_subcommand(subcommands, word.as_bytes(), true)
        .map(|index| subcommands[index])
        .ok_or_else(|| {
            CmdError::with_error_code(
                String::from_utf8_lossy(&unknown_subcommand_message(
                    subcommands,
                    word.as_bytes(),
                    true,
                    b"",
                )),
                tcl_syntax::list::join_list(["TCL", "LOOKUP", "SUBCOMMAND", word]),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&[u8]]) -> Vec<Vec<u8>> {
        items.iter().map(|s| s.to_vec()).collect()
    }

    #[test]
    fn create_table_has_no_namespace_option() {
        // tclsh 8.6.16/9.0.4: `namespace ensemble create -namespace ::x` →
        // bad option "-namespace": must be -command, -map, -parameters,
        // -prefixes, -subcommands, or -unknown.
        let error = CreateOption::resolve(b"-namespace").unwrap_err();
        assert_eq!(
            error.message().unwrap(),
            "bad option \"-namespace\": must be -command, -map, -parameters, -prefixes, -subcommands, or -unknown"
        );
        assert_eq!(
            error.error_code().unwrap(),
            Some("TCL LOOKUP INDEX option -namespace")
        );
        assert_eq!(
            CreateOption::resolve(b"-parameters"),
            Ok(CreateOption::Parameters)
        );
        // Abbreviations come free from flags-0 `Tcl_GetIndexFromObj`.
        assert_eq!(CreateOption::resolve(b"-comm"), Ok(CreateOption::Command));
        assert_eq!(
            CreateOption::resolve(b"-sub"),
            Ok(CreateOption::Subcommands)
        );
        // `-p` prefixes both -parameters and -prefixes.
        assert_eq!(
            CreateOption::resolve(b"-p").unwrap_err().message().unwrap(),
            "ambiguous option \"-p\": must be -command, -map, -parameters, -prefixes, -subcommands, or -unknown"
        );
    }

    #[test]
    fn config_table_has_namespace_but_no_command() {
        assert_eq!(
            ConfigOption::resolve(b"-namespace"),
            Ok(ConfigOption::Namespace)
        );
        assert_eq!(
            ConfigOption::resolve(b"-sub"),
            Ok(ConfigOption::Subcommands)
        );
        assert_eq!(
            ConfigOption::resolve(b"-command")
                .unwrap_err()
                .message()
                .unwrap(),
            "bad option \"-command\": must be -map, -namespace, -parameters, -prefixes, -subcommands, or -unknown"
        );
    }

    #[test]
    fn ensemble_subcommand_scan_matches_c() {
        let subs = v(&[b"bar", b"baz"]);
        assert_eq!(resolve_subcommand(&subs, b"bar", true), Some(0));
        assert_eq!(resolve_subcommand(&subs, b"ba", true), None);
        assert_eq!(resolve_subcommand(&subs, b"ba", false), None);
        assert_eq!(resolve_subcommand(&subs, b"bar", false), Some(0));
        // An exact match beats a longer prefix-sharing entry.
        let subs2 = v(&[b"bar", b"barx"]);
        assert_eq!(resolve_subcommand(&subs2, b"bar", true), Some(0));
        // The empty word: C's zero-length strncmp prefixes every entry, so a
        // one-entry table resolves and a two-entry table is ambiguous.
        assert_eq!(resolve_subcommand(&v(&[b"go"]), b"", true), Some(0));
        assert_eq!(resolve_subcommand(&subs, b"", true), None);
        assert_eq!(resolve_subcommand::<Vec<u8>>(&[], b"", true), None);
    }

    #[test]
    fn invocation_layout_supports_both_runtime_argv_shapes() {
        assert_eq!(
            invocation_layout(4, 0, 2),
            Some(InvocationLayout {
                parameters: 0..2,
                subcommand: 2,
                arguments: 3,
            })
        );
        assert_eq!(
            invocation_layout(5, 1, 2),
            Some(InvocationLayout {
                parameters: 1..3,
                subcommand: 3,
                arguments: 4,
            })
        );
        assert_eq!(invocation_layout(2, 0, 2), None);
        assert_eq!(invocation_layout(3, 1, 2), None);
        assert_eq!(invocation_layout(usize::MAX, usize::MAX, 1), None);
    }

    #[test]
    fn enumeration_keeps_the_comma_before_or_for_two() {
        assert_eq!(subcommand_choices(&v(&[b"go"])), b"go");
        assert_eq!(subcommand_choices(&v(&[b"bar", b"baz"])), b"bar, or baz");
        assert_eq!(subcommand_choices(&v(&[b"a", b"b", b"c"])), b"a, b, or c");
        // The `Tcl_GetIndexFromObj` join differs for two — kept apart on purpose.
        assert_eq!(crate::prefix::choice_list(&["bar", "baz"]), "bar or baz");
    }

    #[test]
    fn miss_messages_match_tclsh() {
        let subs = v(&[b"bar", b"baz"]);
        assert_eq!(
            unknown_subcommand_message(&subs, b"ba", true, b"::e7"),
            b"unknown or ambiguous subcommand \"ba\": must be bar, or baz".to_vec()
        );
        assert_eq!(
            unknown_subcommand_message(&subs, b"ba", false, b"::e7"),
            b"unknown subcommand \"ba\": must be bar, or baz".to_vec()
        );
        assert_eq!(
            unknown_subcommand_message::<Vec<u8>>(&[], b"zz", true, b"::e8"),
            b"unknown subcommand \"zz\": namespace ::e8 does not export any commands".to_vec()
        );
    }
}

/// Actual argument-prefix rewrite retained by an ensemble or alias invocation.
/// It is independent of implementation spelling and does not confer semantics.
/// The word type preserves the runtime's actual values: UTF-8 strings in the
/// VM, byte vectors in the byte-valued Runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentUsageRewrite<W = String> {
    /// Original invocation words replaced by the mapped implementation prefix.
    pub original_prefix: Vec<W>,
    /// The subcommand word as the call wrote it, where `original_prefix` ends
    /// with the full name of an abbreviation: usage names the full name, a
    /// call frame the written word.
    pub written_member: Option<W>,
    /// Number of implementation words removed from an actual usage header.
    pub removed_words: usize,
}

/// An argument-count message apart from the words it names its command by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinUsage<'m> {
    /// The subcommand the message names after the command.
    pub member: Option<&'m [u8]>,
    /// The operands it asks for, after the space before them; a message with
    /// that space and no operand keeps it.
    pub operands: &'m [u8],
}

impl<'m> BuiltinUsage<'m> {
    /// Take apart `message`, raised by the builtin registered as `identity`,
    /// where it names that builtin by its registered name. A command
    /// `tcl::NAME::MEMBER` behind an ensemble raises the message of `NAME
    /// MEMBER`. `None` where it already names `called`, the first word of the
    /// call.
    #[must_use]
    pub fn of(
        message: &'m [u8],
        identity: &str,
        called: &[u8],
        is_member: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        let usage = message
            .strip_prefix(b"wrong # args: should be \"")?
            .strip_suffix(b"\"")?;
        let identity = without_leading_colons(identity);
        if called != identity.as_bytes()
            && let Some(rest) = after_word(usage, called)
            && let Some(member) = rest.split(|&byte| byte == b' ').nth(1)
            && std::str::from_utf8(member).is_ok_and(&is_member)
        {
            return None;
        }
        if let Some(usage) = after_word(usage, identity.as_bytes()) {
            let member = usage
                .split(|&byte| byte == b' ')
                .nth(1)
                .filter(|word| std::str::from_utf8(word).is_ok_and(&is_member));
            return Some(Self {
                member,
                operands: member.map_or(usage, |member| &usage[1 + member.len()..]),
            });
        }
        let [b"tcl", command, member] = qualifier_segments(identity.as_bytes())[..] else {
            return None;
        };
        let usage = after_word(usage, command)?.strip_prefix(b" ")?;
        Some(Self {
            member: None,
            operands: after_word(usage, member)?,
        })
    }

    /// The message with `header`, the rendered words of the call, in front of
    /// the operands.
    #[must_use]
    pub fn respell(&self, header: &[u8]) -> Vec<u8> {
        let mut message = b"wrong # args: should be \"".to_vec();
        message.extend_from_slice(header);
        message.extend_from_slice(self.operands);
        message.push(b'"');
        message
    }
}

/// What follows the whole word `word` at the start of `text`, from the space
/// that ends it.
fn after_word<'t>(text: &'t [u8], word: &[u8]) -> Option<&'t [u8]> {
    let rest = text.strip_prefix(word)?;
    matches!(rest, [] | [b' ', ..]).then_some(rest)
}

impl<W: Clone> ArgumentUsageRewrite<W> {
    /// The replaced words as the call wrote them.
    #[must_use]
    pub fn as_written(mut self) -> Self {
        if let (Some(written), Some(last)) =
            (self.written_member.take(), self.original_prefix.last_mut())
        {
            *last = written;
        }
        self
    }
}

/// Reconstruct a native usage header through retained outer-to-inner rewrites.
/// A usage that omits a removed implementation parameter cannot be rewritten,
/// so it names the implementation's own words.
#[must_use]
pub fn rewrite_argument_usage<W: Clone>(
    header: &[W],
    rewrites: &[ArgumentUsageRewrite<W>],
) -> Vec<W> {
    let mut words = header.to_vec();
    for rewrite in rewrites.iter().rev() {
        if words.len() < rewrite.removed_words {
            return header.to_vec();
        }
        let mut next = rewrite.original_prefix.clone();
        next.extend_from_slice(&words[rewrite.removed_words..]);
        words = next;
    }
    words
}

#[cfg(test)]
mod usage_tests {
    use super::{ArgumentUsageRewrite, BuiltinUsage, rewrite_argument_usage};

    #[test]
    fn a_builtin_usage_is_respelt_only_where_it_names_the_registered_command() {
        let is_member = |word: &str| matches!(word, "length" | "format");
        for (message, identity, header, expected) in [
            ("llength list", "llength", "ll2", Some("ll2 list")),
            ("string length string", "string", "sl", Some("sl string")),
            (
                "string length string",
                "::tcl::string::length",
                "l",
                Some("l string"),
            ),
            ("pwd", "pwd", "::pwd", Some("::pwd")),
            ("ll2 list", "llength", "ll2", None),
            (
                "binary format string",
                "binary",
                "binary format",
                Some("binary format string"),
            ),
            ("sets list", "set", "s", None),
        ] {
            let message = format!("wrong # args: should be \"{message}\"");
            let called = header.split(' ').next().unwrap_or_default();
            let respelt =
                BuiltinUsage::of(message.as_bytes(), identity, called.as_bytes(), is_member)
                    .map(|usage| usage.respell(header.as_bytes()));
            let expected =
                expected.map(|usage| format!("wrong # args: should be \"{usage}\"").into_bytes());
            assert_eq!(respelt, expected, "{message}");
        }
    }

    #[test]
    fn retained_rewrites_preserve_non_unicode_argument_values() {
        let header = vec![b"private".to_vec(), b"worker".to_vec(), vec![0xff, b' ']];
        let rewrites = [ArgumentUsageRewrite {
            original_prefix: vec![vec![0xfe, b' '], b"selected".to_vec()],
            written_member: Some(b"sel".to_vec()),
            removed_words: 2,
        }];
        assert_eq!(
            rewrite_argument_usage(&header, &rewrites),
            vec![vec![0xfe, b' '], b"selected".to_vec(), vec![0xff, b' ']]
        );
        assert_eq!(rewrite_argument_usage(&header[..1], &rewrites), header[..1]);
        let written = rewrites.map(ArgumentUsageRewrite::as_written);
        assert_eq!(
            rewrite_argument_usage(&header, &written),
            vec![vec![0xfe, b' '], b"sel".to_vec(), vec![0xff, b' ']]
        );
    }
}
