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
//! Namespace and package declaration records the analysis reports and
//! binding reads: namespace imports, forgets and exports, and package
//! preference declarations.

use tcl_lexer::Span;

/// A namespace import's resolved source and its original tail pattern.
/// The namespace is a constructed key; the tail is pattern input, not a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureNamespaceImportSource {
    /// Exact selected authored geometry when a naming policy was available.
    /// This is not a live namespace allocation or a completed import.
    pub native_source: Option<tcl_syntax::naming::NativeNamespacePatternSource>,
    /// Constructed source namespace, including the one global root marker.
    pub namespace: String,
    /// Pattern matched against the literal command tail.
    pub tail_pattern: String,
}

impl SignatureNamespaceImportSource {
    /// Retain the selected namespace geometry and pattern without another parse.
    #[must_use]
    pub fn from_native_pattern(
        parts: &tcl_syntax::naming::NativeNamespacePatternParts,
    ) -> Option<Self> {
        use tcl_syntax::naming::NativeNamespacePatternSource;
        let source = parts.source.as_ref()?;
        let namespace = match source {
            NativeNamespacePatternSource::C(path) => {
                String::from_utf8(tcl_syntax::naming::native_namespace_full_name_bytes(path))
                    .ok()?
            }
            NativeNamespacePatternSource::Jim(value) => {
                tcl_syntax::naming::root_unrooted_key(value.try_utf8().ok()?)
            }
        };
        Some(Self {
            native_source: Some(source.clone()),
            namespace,
            tail_pattern: parts.tail.try_utf8().ok()?.to_owned(),
        })
    }

    /// Shared authored projection for import and forget recording.
    #[must_use]
    pub fn pattern_parts_with_policy(
        current: &str,
        written: &str,
        policy: tcl_syntax::naming::NamePolicyProtocol,
        purpose: tcl_syntax::naming::NativeNamePurpose,
    ) -> Option<tcl_syntax::naming::NativeNamespacePatternParts> {
        use tcl_syntax::naming::{NativeNameContext, NativeNameProtocol};
        let root = tcl_core_types::ByteNamespacePath::root();
        match policy.recipe() {
            recipe @ NativeNameProtocol::C(_) => {
                let path = tcl_core_types::ByteNamespacePath::from_segments(
                    tcl_syntax::naming::key_segments(current),
                );
                let addressable =
                    tcl_syntax::naming::native_namespace_source_spelling(recipe, &path)?;
                if addressable != current {
                    return None;
                }
                recipe
                    .namespace_pattern_parts(
                        NativeNameContext::new(&path),
                        written.as_bytes(),
                        purpose,
                    )
                    .ok()
            }
            recipe @ NativeNameProtocol::Jim084 => {
                let namespace = tcl_syntax::naming::unroot_rooted_key(current)?;
                recipe
                    .namespace_pattern_parts(
                        NativeNameContext::with_jim_namespace(&root, namespace.as_bytes()),
                        written.as_bytes(),
                        purpose,
                    )
                    .ok()
            }
        }
    }

    /// Join the retained source key and literal tail without parsing the key.
    #[must_use]
    pub fn constructed_pattern(&self) -> String {
        self.command_key(&self.tail_pattern)
    }

    /// Construct the candidate command for a literal, unqualified command tail.
    #[must_use]
    pub fn command_key(&self, tail: &str) -> String {
        tcl_syntax::naming::rooted_member_key(&self.namespace, tail)
    }

    /// Match a name and return its constructed source key.
    #[must_use]
    pub fn candidate(&self, name: &str) -> Option<String> {
        tcl_syntax::glob::string_match(&self.tail_pattern, name).then(|| self.command_key(name))
    }
}

/// A `namespace import` recorded by the signature scanner.
///
/// Records both direct `namespace import PATTERN` calls and the
/// tcllib `<NS>::import <ALIAS>` wrapper idiom. The latter sets
/// `conjectured` to `true`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureNamespaceImport {
    /// Importing namespace, with leading `::`.
    pub ns: String,
    /// Pattern presentation text. Lookup uses [`Self::source`] and never
    /// reparses this joined spelling as written Tcl input.
    pub pattern: String,
    /// Resolved source projected from written input before namespace joining.
    /// Unqualified invalid import patterns have no source.
    pub source: Option<SignatureNamespaceImportSource>,
    /// Source span of the pattern argument.
    pub range: Span,
    /// `true` when the import is inferred from a tcllib-style
    /// `<NS>::import <ALIAS>` call rather than a direct `namespace
    /// import` invocation.
    pub conjectured: bool,
    /// `true` when the call consumed its leading option word — i.e. the
    /// import is `namespace import -force …`.
    ///
    /// The distinction is not cosmetic: it decides what the import does to a
    /// command of the same name that the importing namespace *already* holds
    /// (tclsh 8.6.14 / 9.0.4).
    ///
    /// - Without `-force`, the import **fails**: `namespace eval ::dst {proc
    ///   p {} {return LOCAL}}` then `namespace eval ::dst {namespace import
    ///   ::src::*}` raises `can't import command "p": already exists`, the
    ///   rest of that script never runs, and `::dst::p` still runs `LOCAL`
    ///   (`namespace origin ::dst::p` → `::dst::p`). The import installed
    ///   nothing.
    /// - With `-force`, the import silently **replaces** the local command:
    ///   `::dst::p` then runs `SRC` and `namespace origin ::dst::p` →
    ///   `::src::p`.
    ///
    /// Which leading words are options, and how many are consumed, is
    /// registry data (`IMPORT_OPTIONS` + `SubCommand::max_leading_option_words`
    /// = 1) — this flag is "the declared leading option word was consumed",
    /// not a `-force` string match, exactly as `namespace export`'s
    /// [`SignatureNamespaceExport::clears`] is.
    pub forced: bool,
}

/// A `namespace forget` **event** recorded by the signature scanner.
///
/// `namespace import` does not create a permanent name: `namespace forget`
/// removes the alias again, and a later bare call is `invalid command name`
/// (tclsh 8.6.14 / 9.0.4, byte-identical):
///
/// ```tcl
/// namespace eval ::src { proc p {} {return P}; namespace export p }
/// namespace eval ::dst { namespace import ::src::* }
/// namespace eval ::dst { p }                  ;# → P
/// namespace eval ::dst { namespace forget ::src::p }
/// namespace eval ::dst { p }                  ;# → invalid command name "p"
/// ```
///
/// So the import edge is not a static name-visibility fact but a link with a
/// lifecycle, and these records are the *removal* half of its ordered event
/// log — the exact counterpart of [`SignatureNamespaceExport`]'s `-clear`
/// tombstones, consumed the same way (latest visible event wins, order-gated
/// by `analyser::indirection::in_effect`) through
/// `tcl_lsp_core::namespace_import::alias_live_at`.
///
/// # Two pattern shapes
///
/// `Tcl_ForgetImport` (`tclNamesp.c`) branches on whether the pattern is
/// qualified, and both forms are confirmed against tclsh:
///
/// - **Qualified** (`namespace forget ::src::p`, `::src::*`) — every command
///   in `::src` matching the tail pattern has its *import* in the current
///   namespace removed. [`Self::source_ns`] is `Some("::src")`.
/// - **Simple** (`namespace forget p`, `*`) — every *imported* command of the
///   current namespace whose own name matches the pattern is removed,
///   whatever it was imported from. [`Self::source_ns`] is `None`.
///   (With `::dst::p` imported from `::src`, `namespace eval ::dst
///   {namespace forget p}` leaves `info commands ::dst::*` empty and raises
///   no error.)
///
/// Forgetting a name that was never imported is a silent no-op, not an error
/// — only an unknown *namespace* in a qualified pattern errors (`unknown
/// namespace in namespace forget pattern "::nope::x"`), which is a
/// diagnostics question, not a resolution one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureNamespaceForget {
    /// The namespace the forget runs in — the one losing the aliases, with
    /// leading `::`.
    pub ns: String,
    /// The pattern's source namespace with leading `::` when the pattern was
    /// qualified (`::src` for `::src::p`), `None` for a simple pattern.
    ///
    /// `None` matches *any* source: a simple pattern is matched against the
    /// forgetting namespace's own imported command names.
    pub source_ns: Option<String>,
    /// The pattern's final `::`-segment, exactly as written (`p`, `*`,
    /// `get*`) — matched against a command's bare name with Tcl glob
    /// semantics.
    pub pattern: String,
    /// Source span of the pattern argument.
    pub range: Span,
}

/// One `namespace export` **event** recorded by the signature scanner.
///
/// Gates which commands a wildcard `namespace import NS::*` elsewhere may
/// actually reach: real Tcl only imports names `NS` has exported
/// (`Tcl_Export`, `tclNamesp.c`) — an unexported sibling command living in
/// `NS` is not reachable through the import at all (tclsh9.0/8.6-verified:
/// `invalid command name` calling it bare).
///
/// # Why an event log, not a set
///
/// A namespace's export list is *mutable state on a timeline*, and
/// `namespace import` snapshots it at the instant the import runs — later
/// changes never reach back. Both directions are observable on
/// tclsh 8.6.14 / 9.0.4:
///
/// - `namespace export -clear` **after** an import does not revoke the alias
///   the import already installed: with `::src` exporting `p`, `namespace
///   import ::src::*` in `::dst`, then `namespace export -clear` in `::src`,
///   `::dst::p` still runs `::src::p`.
/// - Exporting a name **after** an import does not add it retroactively:
///   importing `::src::*` while nothing is exported, then `namespace export
///   p`, leaves `::dst::p` an `invalid command name`. Only a *later* import
///   picks the new name up.
///
/// So the records are kept as an ordered, append-only log — one entry per
/// pattern word, plus a [`Self::clears`] tombstone for each `-clear` — and
/// consumers reconstruct the export set *as of a given offset* rather than
/// reading a flat final set. Collapsing `-clear` eagerly (dropping the
/// namespace's earlier entries, as this type's first implementation did)
/// destroys exactly the ordering the snapshot needs.
///
/// Note that an export pattern is a *name pattern*, not a reference to a
/// command: `namespace export p` before `proc p` is written still exports
/// `p` (verified on tclsh), so nothing here is gated on the command existing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureNamespaceExport {
    /// Exporting namespace, with leading `::`.
    pub ns: String,
    /// Exported pattern text, exactly as written. Always relative to `ns`
    /// (Tcl's `namespace export` patterns are simple, unqualified glob
    /// patterns matched against a command's tail name — never `::`-qualified;
    /// a `::`-qualified one is a hard error in real Tcl: `invalid export
    /// pattern "::foo": pattern can't specify a namespace`).
    ///
    /// Empty when this record is a [`Self::clears`] tombstone, which carries
    /// no pattern of its own.
    pub pattern: String,
    /// Source span of the pattern argument — of the `-clear` word itself for
    /// a [`Self::clears`] tombstone.
    pub range: Span,
    /// `true` when this record is the `-clear` tombstone of a `namespace
    /// export -clear ?pattern …?` call rather than an exported pattern.
    ///
    /// A tombstone revokes every pattern this namespace recorded *before* it;
    /// the same call's own patterns are recorded after it and survive
    /// (`namespace export a b; namespace export -clear p` leaves exactly `p`
    /// exported — verified on tclsh).
    pub clears: bool,
}

/// A `package prefer latest` invocation — the one form of `package
/// prefer` that changes anything.
///
/// `package prefer` sets the interpreter-global rule `package
/// require` uses to choose between the highest acceptable version
/// and the highest acceptable **stable** one.  Only the raise to
/// `latest` is recorded, because it is the only transition that
/// exists:
///
/// * the default is `stable`, so `package prefer stable` from the
///   default changes nothing;
/// * `latest` is sticky — the manpage says an attempt to set it back
///   is silently ineffective, and the interpreter agrees.
///
// tclsh-proof: on tclsh8.6 (8.6.14) `package prefer` → `stable`;
// `package prefer latest` → `latest`; a following `package prefer
// stable` returns `latest` with no error, and `package prefer` still
// answers `latest`.
///
/// So the state at any point is the monotone predicate "has a
/// `package prefer latest` already run", which is why this record
/// carries no mode field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignaturePackagePrefer {
    /// Source span of the `package` command word, matching
    /// [`SignaturePackageRequire::range`]'s anchoring.
    pub range: Span,
    /// `true` when the call is inside a guarded branch (an
    /// `if`/`elseif`/`else` body, a `catch` script, or a
    /// `try`/`on`/`trap`/`finally` clause), so a consumer can refuse
    /// to flip the selection rule on a statement that may not run.
    pub conditional: bool,
}
