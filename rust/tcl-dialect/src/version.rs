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

//! The ordered Tcl release enum behaviour semantics key off, and the
//! three-valued policy type for behaviours a non-Tcl profile has no
//! opinion on.

use std::sync::LazyLock;

use tcl_core_types::Characters;

use crate::DialectProfile;

mod reference_toolchains {
    // tcl-lsp-no-smoke-include
    include!(concat!(env!("OUT_DIR"), "/reference_toolchains.rs"));
}

use reference_toolchains::{REFERENCE_PATCHLEVELS, REFERENCE_SOURCE_TAGS};

/// How Tcl converts a Unicode string representation to binary bytes.
///
/// Tcl 8.x keeps the historic one-byte conversion: each character contributes
/// its low byte. Tcl 9 made that conversion checked, rejecting a code point
/// above `U+00FF`. A byte-array object itself is unaffected: its dedicated
/// byte payload is always returned verbatim. This policy concerns the separate
/// string-to-bytes shimmer used by commands such as `binary encode` and
/// `binary scan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ByteStringEncoding {
    /// Tcl 8.x's legacy low-byte conversion.
    LegacyTruncate,
    /// Tcl 9.x's checked conversion, which rejects code points above `U+00FF`.
    CheckedLatin1,
}

/// Character-counting model used by Tcl string operations.
///
/// Three-valued, because the releases are. Measured with
/// `string length [encoding convertfrom utf-8 …]` on tclsh 8.4.20, 8.5.19,
/// 8.6.18, 9.0.4 and 9.1b0:
///
/// | sequence | 8.4, 8.5 | 8.6 | 9.x |
/// |---|---|---|---|
/// | 2-byte (`é`, `U+00E9`) | 1 | 1 | 1 |
/// | 3-byte (`€`, `U+20AC`) | 1 | 1 | 1 |
/// | 4-byte (`😀`, `U+1F600`) | **4** | 2 | 1 |
///
/// Tcl 8.6 stores `Tcl_UniChar` as a 16-bit unit, so a supplementary-plane
/// character occupies a surrogate pair and contributes two. Tcl 9 widened
/// `Tcl_UniChar` and counts Unicode scalar values.
///
/// 8.4 and 8.5 are neither: their internal UTF-8 caps a character at three
/// bytes (`TCL_UTF_MAX` 3), so a supplementary code point is never assembled
/// into a character at all and each of its four bytes counts as one. That is
/// *not* byte counting — `é` and `€` still count as one apiece, which is why
/// this is its own variant rather than the `Bytes` model a Jim build without
/// `JIM_UTF8` would need (there `é` would count two).
///
/// `string index` shows the same split from the other side: at index 0 of
/// that four-byte string, 8.4/8.5 answer code point 240 (`0xF0`, the raw
/// UTF-8 lead byte), 8.6 answers 55357 (`0xD83D`, the high surrogate), and
/// 9.x answers 128512 (`U+1F600`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringCharacterModel {
    /// Tcl 8.4-8.5: count BMP characters, but a supplementary code point
    /// counts as its four UTF-8 bytes (`TCL_UTF_MAX` 3).
    BmpCharsElseUtf8Bytes,
    /// Tcl 8.6: count UTF-16 code units.
    Utf16CodeUnits,
    /// Tcl 9.x: count Unicode scalar values.
    UnicodeScalars,
}

impl StringCharacterModel {
    /// Every model, so a consumer reasoning across releases cannot silently
    /// miss one — the two-valued unanimity rule this replaced was wrong for
    /// any profile spanning 8.4 or 8.5.
    pub const ALL: &'static [Self] = &[
        Self::BmpCharsElseUtf8Bytes,
        Self::Utf16CodeUnits,
        Self::UnicodeScalars,
    ];

    /// The number of Tcl characters `value` holds under this model: the
    /// [`Self::units`] it spans.
    ///
    /// The one place the counting rule lives, so a compile-time fold and a
    /// runtime `string length` cannot drift apart.
    #[must_use]
    pub fn count(self, value: &str) -> usize {
        match self {
            Self::UnicodeScalars => value.chars().count(),
            Self::BmpCharsElseUtf8Bytes | Self::Utf16CodeUnits => {
                self.units(value).map(|run| run.units).sum()
            }
        }
    }

    /// `value`'s characters as this model addresses them, in order: each
    /// run is a character a Rust string holds and the number of the model's
    /// units it spans.
    ///
    /// - 8.4/8.5 never assemble a supplementary scalar (`TCL_UTF_MAX` 3):
    ///   its units are its four UTF-8 bytes, each an ordinary character
    ///   `U+0000`–`U+00FF`, so it yields four one-unit runs. Measured with
    ///   `scan [string index $s $i] %c` over a literal U+1D11E on tclsh
    ///   8.4.20 and 8.5.19: 240, 157, 132, 158.
    /// - 8.6 splits a supplementary scalar into a UTF-16 surrogate pair
    ///   (55348, 56606 on tclsh 8.6.18). A lone surrogate is not a value a
    ///   Rust string holds, so the pair stays one run spanning two units
    ///   (the boundary in `semantic-aot-optimisation.md` § *Tcl 8
    ///   supplementary-character boundary*).
    /// - 9.x: one run per scalar.
    ///
    /// Every other character is one run of one unit under every model.
    #[must_use]
    pub fn units(self, value: &str) -> CharacterUnits<'_> {
        CharacterUnits {
            model: self,
            chars: value.chars(),
            bytes: [0; 4],
            next_byte: 0,
            byte_len: 0,
        }
    }

    /// Expand one code point into the units addressed by character indices.
    /// `out` receives one to four entries, with isolated surrogates
    /// passed through as one unit.
    pub fn address_codepoint(self, point: u32, out: &mut [u32; 4]) -> usize {
        if let Some(ch) = char::from_u32(point)
            && ch.len_utf16() == 2
        {
            match self {
                Self::BmpCharsElseUtf8Bytes => {
                    for (unit, byte) in out.iter_mut().zip(ch.encode_utf8(&mut [0; 4]).bytes()) {
                        *unit = u32::from(byte);
                    }
                    return 4;
                }
                Self::Utf16CodeUnits => {
                    for (unit, &half) in out.iter_mut().zip(ch.encode_utf16(&mut [0; 2]).iter()) {
                        *unit = u32::from(half);
                    }
                    return 2;
                }
                Self::UnicodeScalars => {}
            }
        }
        out[0] = point;
        1
    }

    /// The character count `model` defines, or — when no release is selected —
    /// the count **every** model agrees on, if they all agree.
    ///
    /// A dialect that names no runtime release still counts every string
    /// outside the supplementary planes identically under all three models, so
    /// a consumer keeps those answers and gives up only the genuinely
    /// ambiguous ones rather than declining wholesale.
    ///
    /// Unanimity is over `ALL`, not over a hardcoded pair: a rule written from
    /// the 8.6/9.0 pair alone answers 2 for a supplementary character under a
    /// profile that also spans 8.4, where the real answer is 4.
    #[must_use]
    pub fn count_for(model: Option<Self>, value: &str) -> Option<usize> {
        if let Some(model) = model {
            return Some(model.count(value));
        }
        let mut counts = Self::ALL.iter().map(|m| m.count(value));
        let first = counts.next()?;
        counts.all(|c| c == first).then_some(first)
    }
}

/// One run of [`StringCharacterModel::units`]: a character a Rust string
/// holds and the number of the model's units it spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitRun {
    /// The character, as the model's units materialise it.
    pub held: char,
    /// 1, or more where the model's units for `held` cannot be held apart.
    pub units: usize,
}

/// The iterator [`StringCharacterModel::units`] returns.
#[derive(Debug, Clone)]
pub struct CharacterUnits<'a> {
    model: StringCharacterModel,
    chars: core::str::Chars<'a>,
    /// The UTF-8 bytes of a supplementary scalar 8.4/8.5 never assembled.
    bytes: [u8; 4],
    next_byte: usize,
    byte_len: usize,
}

impl Iterator for CharacterUnits<'_> {
    type Item = UnitRun;

    fn next(&mut self) -> Option<UnitRun> {
        if self.next_byte < self.byte_len {
            let byte = self.bytes[self.next_byte];
            self.next_byte += 1;
            return Some(UnitRun {
                held: char::from(byte),
                units: 1,
            });
        }
        let held = self.chars.next()?;
        if u32::from(held) <= 0xFFFF {
            return Some(UnitRun { held, units: 1 });
        }
        Some(match self.model {
            StringCharacterModel::BmpCharsElseUtf8Bytes => {
                self.byte_len = held.encode_utf8(&mut self.bytes).len();
                self.next_byte = 1;
                UnitRun {
                    held: char::from(self.bytes[0]),
                    units: 1,
                }
            }
            StringCharacterModel::Utf16CodeUnits => UnitRun {
                held,
                units: held.len_utf16(),
            },
            StringCharacterModel::UnicodeScalars => UnitRun { held, units: 1 },
        })
    }
}

/// One package a bare interpreter pre-provides for the core itself
/// ([`TclVersion::core_provided_packages`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorePackage {
    /// The `package provide` name, spelled as C registers it.
    pub name: &'static str,
    /// The version C provides it at.
    pub version: &'static str,
    /// Whether C also registers a `package ifneeded` stub for it, so the
    /// name appears in `package versions`.
    ///
    /// Measured: only the `TclOO` spellings carry one — `package ifneeded
    /// TclOO 1.3.1` is `# Already present, OK?` on `tclsh9.0` while
    /// `package versions Tcl` is empty on every release (oo-0.9).
    pub ifneeded_stub: bool,
}

impl CorePackage {
    /// The built-in loader registered for this package, when the release has one.
    #[must_use]
    pub const fn ifneeded_script(self) -> Option<&'static str> {
        if self.ifneeded_stub {
            Some("# Already present, OK?")
        } else {
            None
        }
    }

    /// A core entry C provides but registers no `ifneeded` stub for
    /// (`Tcl`, `tcl`).
    const fn core(name: &'static str, version: &'static str) -> Self {
        Self {
            name,
            version,
            ifneeded_stub: false,
        }
    }

    /// A `TclOO` entry, which C's `initScript` also gives an `ifneeded` stub.
    const fn tcloo(name: &'static str, version: &'static str) -> Self {
        Self {
            name,
            version,
            ifneeded_stub: true,
        }
    }
}

/// A specific Tcl release whose **compile-time** semantics a constant fold may
/// depend on — e.g. `string is integer` is unbounded on 9.0 but caps at
/// `2³²-1` on 8.x, and `string is wideinteger` / `entier` / `dict` and
/// `format %b` don't exist (they *raise*) before a given release.  Ordered, so
/// a fold can test `version >= TclVersion::V8_5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TclVersion {
    /// Tcl 8.4.
    V8_4,
    /// Tcl 8.5.
    V8_5,
    /// Tcl 8.6.
    V8_6,
    /// Tcl 9.0.
    V9_0,
    /// Tcl 9.1. Shares 9.0's compile-time fold semantics (a superset release);
    /// ordered after `V9_0` so `>= V9_0` gates include it.
    V9_1,
}

/// How an ARE reads its numeric escapes (`lexescape` in `regc_lex.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RegexEscapes {
    /// 8.4 and 8.5: `\x` takes up to 255 digits, `\u` exactly four, `\U`
    /// exactly eight, and the character keeps the low 16 bits.
    Tcl84,
    /// 8.6: `\x` takes one or two digits, and `\U` past the BMP is U+FFFD.
    Tcl86,
    /// 9.0 on: as 8.6, with every scalar value in reach of `\U`.
    #[default]
    Tcl90,
}

impl TclVersion {
    /// Every Tcl release line modelled by this enum, in release order.
    ///
    /// Consumers that need to enumerate supported releases (for example, to
    /// locate release-namespaced persisted data) must use this table rather
    /// than rebuilding the vocabulary beside their own parser.
    pub const ALL: [Self; 5] = [Self::V8_4, Self::V8_5, Self::V8_6, Self::V9_0, Self::V9_1];

    const fn reference_index(self) -> usize {
        match self {
            Self::V8_4 => 0,
            Self::V8_5 => 1,
            Self::V8_6 => 2,
            Self::V9_0 => 3,
            Self::V9_1 => 4,
        }
    }

    /// Compatibility parser for a dialect name at an external boundary.
    ///
    /// Typed compiler and registry paths use [`Self::from_profile`]. An
    /// unversioned (`"tcl"`) or unknown name, and a profile whose release nothing
    /// measured, has no fold version, so versioned folds return only their
    /// invariant subset.
    #[must_use]
    pub fn from_dialect(dialect: Option<&str>) -> Option<Self> {
        dialect
            .and_then(DialectProfile::find)
            .and_then(Self::from_profile)
    }

    /// Return the release fact represented by an already-resolved profile: its
    /// [`DialectProfile::evaluation_point`], the release its measurement stands
    /// behind, never one read off its name.
    #[must_use]
    pub fn from_profile(profile: &DialectProfile) -> Option<Self> {
        profile.evaluation_point()
    }

    /// Map a `package require Tcl` version string (`"8.6"`, `"9.0"`,
    /// `"8.6.10"`) to the release enum, or `None` for anything the enum
    /// does not model — callers treat `None` as "no floor", never as an
    /// error.
    #[must_use]
    pub fn from_package_version(version: &str) -> Option<Self> {
        let mut parts = version.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next().and_then(|m| m.parse::<u32>().ok())?;
        match (major, minor) {
            (8, 4) => Some(Self::V8_4),
            (8, 5) => Some(Self::V8_5),
            (8, 6) => Some(Self::V8_6),
            (9, 0) => Some(Self::V9_0),
            (9, 1) => Some(Self::V9_1),
            _ => None,
        }
    }

    /// The `major.minor` string this release reports as
    /// `[package provide Tcl]`.
    ///
    /// The real interpreter reports a full patchlevel (`9.0.4`), but every
    /// requirement form compares major-then-minor first, so the two-component
    /// form answers identically for any requirement that does not name a patch
    /// level — and the enum models no patch levels to name.
    #[must_use]
    pub fn version_string(self) -> &'static str {
        match self {
            Self::V8_4 => "8.4",
            Self::V8_5 => "8.5",
            Self::V8_6 => "8.6",
            Self::V9_0 => "9.0",
            Self::V9_1 => "9.1",
        }
    }

    /// The release line `text` spells, if it is one of the ladder's own.
    ///
    /// The inverse of [`Self::version_string`], for reading a compiled
    /// surface window's bound back onto the enum.
    #[must_use]
    pub fn from_version_string(text: &str) -> Option<Self> {
        [Self::V8_4, Self::V8_5, Self::V8_6, Self::V9_0, Self::V9_1]
            .into_iter()
            .find(|version| version.version_string() == text)
    }

    /// The canonical plain-Tcl dialect profile for this release line.
    ///
    /// This is the bridge from an engine's runtime-version setting to the
    /// profile-owned expression grammar and command surface. Keeping it beside
    /// the release vocabulary avoids every consumer rebuilding a versioned
    /// dialect name when it needs registry data.
    #[must_use]
    pub const fn dialect_profile_name(self) -> &'static str {
        match self {
            Self::V8_4 => "tcl8.4",
            Self::V8_5 => "tcl8.5",
            Self::V8_6 => "tcl8.6",
            Self::V9_0 => "tcl9.0",
            Self::V9_1 => "tcl9.1",
        }
    }

    /// The full `major.minor.patch` string an engine emulating this release
    /// reports as `[info patchlevel]` / `$tcl_patchLevel`.
    ///
    /// [`Self::version_string`] answers the two-component question every
    /// `package vsatisfies` comparison actually asks; this answers the
    /// *reporting* question, which needs a third component because C Tcl
    /// always has one and scripts parse it.  The patch digit names the
    /// upstream release each of this project's engines was re-derived from —
    /// the tarballs under `tmp/` — so `tcl-vm` and `runtime/rust` cannot
    /// report different patch levels for the same emulated release by each
    /// keeping their own table.
    ///
    /// A release line the engines have no pinned reference build for reports
    /// `.0`, which is the honest answer: the line's semantics are modelled,
    /// no specific build is.
    ///
    /// A pinned pre-release is spelt the way C spells it — the 9.1 beta was
    /// `9.1b0`, a two-component version with a beta suffix rather than a third
    /// numeric component — and `package vsatisfies 9.1b0 9.1` is `1` on every
    /// release that can parse the string (8.5+), so such a suffix is a
    /// legitimate version, not a display decoration.
    #[must_use]
    pub fn patchlevel(self) -> &'static str {
        REFERENCE_PATCHLEVELS[self.reference_index()]
    }

    /// Upstream Tcl/Tk source tag pinned for this release's conformance
    /// toolchain.
    ///
    /// The language-neutral manifest beside this crate owns the tag together
    /// with [`Self::patchlevel`]. Test discovery and shell setup consume this
    /// release fact instead of maintaining their own Tcl/Tk tag maps.
    #[must_use]
    pub fn reference_source_tag(self) -> &'static str {
        REFERENCE_SOURCE_TAGS[self.reference_index()]
    }

    /// The core packages a bare interpreter of this release pre-provides —
    /// restricted to the ones this project's engines actually implement,
    /// because `package provide` is a promise that `package require` will
    /// hand back a working command surface.
    ///
    /// Measured on the reference interpreters (`package names` in a fresh
    /// `tclsh`, then `package provide`/`package ifneeded` for each):
    ///
    /// | release | `Tcl` | `tcl` | `TclOO` | `tcl::oo` |
    /// |---|---|---|---|---|
    /// | 8.4.20 | `8.4` | — | — | — |
    /// | 8.5.19 | `8.5.19` | — | — | — |
    /// | 8.6.14 | `8.6.14` | — | `1.1.0` | — |
    /// | 9.0.4 | `9.0.4` | `9.0.4` | `1.3.1` | `1.3.1` |
    /// | 9.1.0 | `9.1.0` | `9.1.0` | `1.3.1` | `1.3.1` |
    ///
    /// Three release facts sit in that table, and every one of them changes
    /// what a script sees:
    ///
    /// - The lowercase `tcl` spelling arrives with Tcl 9 (TIP 590's
    ///   all-lowercase naming). Library code such as `tm.tcl` reads
    ///   `[package provide tcl]`, so an 8.x engine that provides it takes a
    ///   different branch than `tclsh8.6` does.
    /// - Tcl 8.4 provides `TCL_VERSION`, not `TCL_PATCH_LEVEL`
    ///   (`Tcl_CreateInterp` passes `TCL_VERSION` to `Tcl_PkgProvideEx`), so
    ///   `tclsh8.4` answers `package provide Tcl` with the two-component
    ///   `8.4`. Every later release answers with the patch level.
    /// - `TclOO` is a separate 8.5-era extension: it is not pre-provided
    ///   before 8.6, and 8.6 carries `1.1.0` against 9.x's `1.3.1`, with no
    ///   lowercase `tcl::oo` co-provide before 9.
    ///
    /// The `tcl::tommath`, `zlib`, and `tcl::zlib` entries the reference
    /// interpreters also pre-provide are deliberately absent: neither engine
    /// implements those surfaces, and claiming them would turn a
    /// `package require` failure into a later `invalid command name`.
    ///
    /// The `Tcl` version below is always [`Self::patchlevel`] (8.4 aside),
    /// which is the engines' *pinned* build, while the 8.6
    /// interpreter the row above was measured on is 8.6.14. The patch digit
    /// is the one thing in the table that names a build rather than a
    /// release rule; `core_package_tracks_the_patch_level` pins the
    /// relationship so the two cannot drift apart.
    #[must_use]
    pub const fn core_provided_packages(self) -> &'static [CorePackage] {
        const TCL_8_4: &[CorePackage] = &[CorePackage::core("Tcl", "8.4")];
        const TCL_8_5: &[CorePackage] = &[CorePackage::core("Tcl", REFERENCE_PATCHLEVELS[1])];
        const TCL_8_6: &[CorePackage] = &[
            CorePackage::core("Tcl", REFERENCE_PATCHLEVELS[2]),
            CorePackage::tcloo("TclOO", "1.1.0"),
        ];
        const TCL_9_0: &[CorePackage] = &[
            CorePackage::core("Tcl", REFERENCE_PATCHLEVELS[3]),
            CorePackage::core("tcl", REFERENCE_PATCHLEVELS[3]),
            CorePackage::tcloo("TclOO", "1.3.1"),
            CorePackage::tcloo("tcl::oo", "1.3.1"),
        ];
        const TCL_9_1: &[CorePackage] = &[
            CorePackage::core("Tcl", REFERENCE_PATCHLEVELS[4]),
            CorePackage::core("tcl", REFERENCE_PATCHLEVELS[4]),
            CorePackage::tcloo("TclOO", "1.3.1"),
            CorePackage::tcloo("tcl::oo", "1.3.1"),
        ];
        match self {
            Self::V8_4 => TCL_8_4,
            Self::V8_5 => TCL_8_5,
            Self::V8_6 => TCL_8_6,
            Self::V9_0 => TCL_9_0,
            Self::V9_1 => TCL_9_1,
        }
    }

    /// What `::oo::version` and `::oo::patchlevel` hold, from 8.6.
    #[must_use]
    pub const fn tcloo_versions(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::V8_4 | Self::V8_5 => None,
            Self::V8_6 => Some(("1.1.0", "1.1.0")),
            Self::V9_0 | Self::V9_1 => Some(("1.3", "1.3.1")),
        }
    }

    /// Whether a bare `tclsh` of this release already provides `package`.
    ///
    /// [`Self::core_provided_packages`] plus the three packages our engines
    /// leave out: `tcl::tommath` (8.5 on), `zlib` (8.6) and `tcl::zlib` (9.0
    /// on). Measured with `package names` on 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
    /// 9.1.0.
    #[must_use]
    pub fn interpreter_provides_package(self, package: &str) -> bool {
        self.core_provided_packages()
            .iter()
            .any(|core| core.name == package)
            || match package {
                "tcl::tommath" => self >= Self::V8_5,
                "zlib" => self == Self::V8_6,
                "tcl::zlib" => self >= Self::V9_0,
                _ => false,
            }
    }

    /// Whether this core retains Tcl 8's namespace-scope lookup fallback.
    ///
    /// At namespace scope, an unqualified variable name first probes the
    /// current namespace. Through Tcl 8.6 it then probes the global namespace;
    /// Tcl 9.0 removed that second probe (TIP 278). This belongs to the
    /// version-profile vocabulary so runtimes do not each encode a release
    /// comparison beside their variable resolver.
    #[must_use]
    pub const fn namespace_var_global_fallback(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5 | Self::V8_6)
    }

    /// Whether variable traces recover an array element the access spelling
    /// does not name.
    ///
    /// Tcl 9.0 added it in three places at once — `TclVarFindHiddenArray`
    /// (`tclInt.h` 9.0.4:866), the `part2` recovery in `TclCallVarTraces`
    /// (`tclTrace.c` 9.0.4:2560-2565) and the same recovery in
    /// `UnsetVarStruct` (`tclVar.c` 9.0.4:2638-2642); 8.4/8.5/8.6 have none of
    /// them. Two consequences are visible from script: an alias into an element
    /// (`upvar #0 a(k) e; set e 5`) fires the containing array's traces too and
    /// reports `name2 = k`, and `unset a(k)` reports `name1 = a(k)` rather than
    /// the split-off base. Measured on tclsh 8.4.20, 8.5.19, 8.6.16 (off) and
    /// 9.0.4, 9.1b0 (on). This belongs to the version-profile vocabulary so
    /// runtimes do not each encode a release comparison beside their trace
    /// dispatcher.
    #[must_use]
    pub const fn traces_recover_linked_array_element(self) -> bool {
        matches!(self, Self::V9_0 | Self::V9_1)
    }

    /// Whether a trace on an element, reached through an alias, gets the
    /// element's key as `name2`. 8.6.19 has only this part of
    /// [`Self::traces_recover_linked_array_element`], and not for `unset`.
    #[must_use]
    pub const fn traces_name_linked_array_element(self) -> bool {
        matches!(self, Self::V8_6 | Self::V9_0 | Self::V9_1)
    }

    /// Whether the error of a failed trace on an element, reached through the
    /// alias `e`, names `e(key)` instead of `e`. Measured on tclsh 8.6.19 (on)
    /// and 9.0.5 (off).
    #[must_use]
    pub const fn trace_errors_name_linked_array_element(self) -> bool {
        matches!(self, Self::V8_6)
    }

    /// Whether `upvar` refuses a namespace alias to a variable whose array or
    /// namespace is gone, as it does one to a procedure's variable. Measured
    /// on tclsh 8.6.19 (on) and 9.0.5 (off).
    #[must_use]
    pub const fn upvar_refuses_orphaned_target(self) -> bool {
        matches!(self, Self::V8_6)
    }

    /// Whether a failed read of an `env` element unsets the element when the
    /// environment no longer holds it. Only the `EnvTraceProc` of 8.6.19 and
    /// 9.0.5 does.
    #[must_use]
    pub const fn failed_env_read_unsets_element(self) -> bool {
        matches!(self, Self::V8_6 | Self::V9_0)
    }

    /// Whether an ARE accepts `\z` as a synonym for the `\Z` end-of-string
    /// anchor. Tcl 9.1.0 added it (`regc_lex.c`, ticket fbc56b259e); tclsh
    /// 8.4.20 through 9.0.4 and the 9.1b0 beta reject it as `invalid escape \
    /// sequence`.
    #[must_use]
    pub const fn regex_z_anchor(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// The Unicode tables behind the release's character classes and case
    /// conversions.
    #[must_use]
    pub const fn characters(self) -> Characters {
        match self {
            Self::V8_4 => Characters::Tcl84,
            Self::V8_5 => Characters::Tcl85,
            Self::V8_6 => Characters::Tcl86,
            Self::V9_0 => Characters::Tcl90,
            Self::V9_1 => Characters::Tcl91,
        }
    }

    /// Whether every patch release of this version classes and converts `c`
    /// alike, so that a rewrite may rest on it. 8.6's tables went from
    /// Unicode 6.2, which 8.4.20 has too, to 18: a character that 8.4.20 and
    /// 8.6.19 read alike stayed the same. So must the characters that convert
    /// to `c`, which match it without case.
    #[must_use]
    pub fn patch_releases_agree_on(self, c: char) -> bool {
        static LATER_CASE_PARTNERS: LazyLock<Vec<char>> = LazyLock::new(|| {
            Characters::Tcl86
                .cased(0x80, 0xFFFF)
                .filter(|&cased| !Characters::Tcl86.agrees_with(Characters::Tcl84, cased))
                .flat_map(|cased| Characters::Tcl86.case_variants(cased))
                .collect()
        });
        if self != Self::V8_6 || c.is_ascii() {
            return true;
        }
        self.characters().agrees_with(Characters::Tcl84, c) && !LATER_CASE_PARTNERS.contains(&c)
    }

    /// How an ARE reads its numeric escapes.
    #[must_use]
    pub const fn regex_escapes(self) -> RegexEscapes {
        match self {
            Self::V8_4 | Self::V8_5 => RegexEscapes::Tcl84,
            Self::V8_6 => RegexEscapes::Tcl86,
            Self::V9_0 | Self::V9_1 => RegexEscapes::Tcl90,
        }
    }

    /// Tcl 8.6.19 and 9.0.5 keep the initial subject boundary across `-all`
    /// searches and try a final empty match at the end of the subject. The
    /// pinned 9.1.0 predates that patch.
    #[must_use]
    pub const fn regex_keeps_initial_subject(self) -> bool {
        matches!(self, Self::V8_6 | Self::V9_0)
    }

    /// Whether `-all` resumes alike in every patch release of this version,
    /// so that a rewrite may rest on
    /// [`regex_keeps_initial_subject`](Self::regex_keeps_initial_subject).
    /// 8.6.18, 9.0.4 and older start a new subject.
    #[must_use]
    pub const fn patch_releases_resume_alike(self) -> bool {
        !matches!(self, Self::V8_6 | Self::V9_0)
    }

    /// Whether compiled `regexp` checks a pattern that starts with a dash for
    /// a switch, as the command does. 8.6.19 and 9.0.5 do; the pinned 9.1.0
    /// predates that patch.
    #[must_use]
    pub const fn compiled_regexp_checks_switches(self) -> bool {
        matches!(self, Self::V8_6 | Self::V9_0)
    }

    /// Tcl 8.4 and 8.5 replace a regexp or regsub output-variable store
    /// failure with their own error naming the target variable. Later
    /// releases preserve the variable store's error.
    #[must_use]
    pub const fn regex_store_error_names_variable(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// The prefix `CompileRegexp` (`tclRegexp.c`) puts before a regex compile
    /// error's detail. Tcl 9.0 reworded it: tclsh 8.4.20, 8.5.19 and 8.6.18
    /// say `couldn't compile …`, 9.0.4 and 9.1.0 say `cannot compile …`.
    #[must_use]
    pub const fn regex_compile_error_prefix(self) -> &'static str {
        match self {
            Self::V8_4 | Self::V8_5 | Self::V8_6 => "couldn't compile regular expression pattern: ",
            Self::V9_0 | Self::V9_1 => "cannot compile regular expression pattern: ",
        }
    }

    /// The release-defined conversion used when a string is consumed as raw
    /// binary data. See [`ByteStringEncoding`] for the Tcl 8/Tcl 9 split.
    #[must_use]
    pub const fn byte_string_encoding(self) -> ByteStringEncoding {
        match self {
            Self::V8_4 | Self::V8_5 | Self::V8_6 => ByteStringEncoding::LegacyTruncate,
            Self::V9_0 | Self::V9_1 => ByteStringEncoding::CheckedLatin1,
        }
    }

    /// Whether this release reads a script file as UTF-8. 9.0 does; 8.4–8.6
    /// read it in `encoding system`, which follows the locale, so the bytes
    /// of `é` are two characters under `iso8859-1` (#2129). The front end
    /// decodes every file as UTF-8: a non-ASCII literal holds the value it
    /// analyses, and a non-ASCII value written into the source reads back as
    /// itself, only where this holds.
    #[must_use]
    pub const fn reads_source_as_utf8(self) -> bool {
        matches!(self, Self::V9_0 | Self::V9_1)
    }

    /// The package-version spelling this release reads.
    ///
    /// Tcl 8.4 reads dotted numbers only. Tcl 8.5 (TIP 268) added the `a` and
    /// `b` separators, and Tcl 9 stops at the first `+`. Keep this release fact
    /// on the version vocabulary so package commands and shared version helpers
    /// cannot drift apart.
    const fn package_version_grammar(self) -> PackageVersionGrammar {
        match self {
            Self::V8_4 => PackageVersionGrammar::Numeric,
            Self::V8_5 | Self::V8_6 => PackageVersionGrammar::Prerelease,
            Self::V9_0 | Self::V9_1 => PackageVersionGrammar::PrereleaseAndSuffix,
        }
    }

    /// The release-defined unit used by `string length` and character indices.
    #[must_use]
    pub const fn string_character_model(self) -> StringCharacterModel {
        match self {
            // 8.4/8.5 cap a character at three UTF-8 bytes, so a
            // supplementary code point is never assembled and counts as its
            // four bytes — measured 4, where the 8.6 surrogate model says 2.
            Self::V8_4 | Self::V8_5 => StringCharacterModel::BmpCharsElseUtf8Bytes,
            Self::V8_6 => StringCharacterModel::Utf16CodeUnits,
            Self::V9_0 | Self::V9_1 => StringCharacterModel::UnicodeScalars,
        }
    }

    /// The canonical dialect-profile name for this release (`"tcl8.6"`), the
    /// inverse of [`Self::from_dialect`].
    ///
    /// Lets an embedder that selected a release (a `--tcl-version` flag) name
    /// the same dialect to the *compiler*, so codegen targets the release the
    /// runtime was built for instead of defaulting to the permissive profile.
    #[must_use]
    pub const fn dialect_name(self) -> &'static str {
        match self {
            Self::V8_4 => "tcl8.4",
            Self::V8_5 => "tcl8.5",
            Self::V8_6 => "tcl8.6",
            Self::V9_0 => "tcl9.0",
            Self::V9_1 => "tcl9.1",
        }
    }

    /// The release's numeric-literal grammar — the single mapping every
    /// consumer of [`crate::NumberSyntax`] derives from, so the runtime, the
    /// compiler's const-folder, the analyser and the lexer grammar cannot
    /// disagree about which release accepts what.
    ///
    /// `0b`/`0o` arrive in 8.5 and `0d` / `_` separators in 9.0, which also
    /// drops octal-by-leading-zero; see [`crate::NumberSyntax`] for the
    /// per-release evidence.
    #[must_use]
    pub const fn number_syntax(self) -> crate::NumberSyntax {
        match self {
            Self::V8_4 => crate::NumberSyntax::Tcl84,
            Self::V8_5 | Self::V8_6 => crate::NumberSyntax::Tcl85,
            Self::V9_0 | Self::V9_1 => crate::NumberSyntax::Tcl90,
        }
    }

    /// Whether `lset` appends when an index equals the length of the list it
    /// addresses, rather than raising `list index out of range`.
    ///
    /// Tcl 8.6 reads the index against `elemCount` inclusive (`TclLsetFlat`,
    /// `tclListObj.c` 8.6.18:1444, `index > elemCount`); 8.4 and 8.5 reject it
    /// (8.4.20:1175 and 8.5.19:1373, `index >= elemCount`). Measured on
    /// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0: `set x {a b c}; lset x 3
    /// Z` raises on the first two and gives `a b c Z` on the rest, and so does
    /// the empty list's `lset x 0 Z`. The rule holds at every level of a
    /// nested index path, and for the `end+1` spelling where the release reads
    /// it as an index at all (8.4 calls it a bad index).
    #[must_use]
    pub const fn lset_appends_at_length(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// [`Self::lset_appends_at_length`] for the release a consumer targets,
    /// or — when it names none — the answer **every** release gives, `None`
    /// where they disagree.
    ///
    /// Unanimity is over [`Self::ALL`], so a document that selects no release
    /// is never told that an `lset` at the length raises (8.4/8.5) or that it
    /// appends (8.6 and later): the boundary index is the one place the
    /// releases split.
    #[must_use]
    pub fn lset_appends_at_length_for(release: Option<Self>) -> Option<bool> {
        if let Some(release) = release {
            return Some(release.lset_appends_at_length());
        }
        let mut answers = Self::ALL.into_iter().map(Self::lset_appends_at_length);
        let first = answers.next()?;
        answers.all(|answer| answer == first).then_some(first)
    }

    /// Whether `lreplace` refuses a `first` past the end of a non-empty list
    /// with `list doesn't contain element FIRST`, the word as given and no
    /// error code (`Tcl_LreplaceObjCmd`, 8.4.20 and 8.5.19: `first >= listLen
    /// && listLen > 0`, after both indices are read); from 8.6 such a `first`
    /// appends. Measured on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0:
    /// `lreplace {a b c} 3 3 x` raises on the first two and gives `a b c x` on
    /// the rest, and `lreplace {} 1 1 x` gives `x` on all five.
    #[must_use]
    pub const fn lreplace_refuses_first_past_end(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether `incr` reads its increment before its variable. 8.4 converts
    /// the increment first on every path (`Tcl_IncrObjCmd`'s
    /// `Tcl_GetLongFromObj`, `INST_INCR_*`'s conversion of the popped operand)
    /// and only then reads the variable (`TclPtrIncrVar`); from 8.5
    /// `TclPtrIncrObjVar` reads the variable first and `TclIncrObj` refuses
    /// the stored value before the increment. Measured on tclsh 8.4.20,
    /// 8.5.19, 8.6.18, 9.0.5 and 9.1.0: `set v x; incr v abc` refuses `abc` on
    /// the first and `x` on the rest, at top level, through a dynamic command
    /// name and in a procedure.
    #[must_use]
    pub const fn incr_reads_increment_first(self) -> bool {
        matches!(self, Self::V8_4)
    }

    /// Whether `INST_NUM_TYPE` tells an integer a C `int` holds from a wider
    /// one, as 8.6's does: `TCL_NUMBER_LONG` (1) only for a value
    /// `Tcl_GetIntFromObj` reads, `TCL_NUMBER_WIDE` (2) for any other integer
    /// `Tcl_GetWideIntFromObj` reads and `TCL_NUMBER_BIG` (3) past that, so
    /// `TclCompileStringIsCmd` compiles `string is integer` to `push 1; eq`.
    /// From 9.0 the codes are 2 for any 64-bit integer and 3 past it, and
    /// `string is integer` compiles to `push 3; le`.
    #[must_use]
    pub const fn numeric_type_tells_c_int(self) -> bool {
        matches!(self, Self::V8_6)
    }

    /// Whether the string rep this release generates for a computed
    /// `INT64_MIN` is `-8` rather than `-9223372036854775808`.
    ///
    /// `TclFormatInt` (`tclUtil.c`, 8.4.20 and 8.5.19) guards the most
    /// negative `long` with `n == -n || intVal == n`, both signed overflow, so
    /// the compiler may drop the test, and the digit loop over the negated
    /// (still negative) value emits one digit and stops at `intVal > 0`.
    /// `UpdateStringOfInt` spells every 64-bit integer through it on LP64.
    /// 8.6 negates through `unsigned long` instead. Measured: `expr {-9223372036854775807 - 1}`,
    /// `expr {~9223372036854775807}` and `expr {int(-9223372036854775808.0)}`
    /// print `-8` (`string length` 2) on tclsh 8.4.20 and 8.5.19, and the
    /// digits on 8.6.18, 9.0.4, 9.1.0 and jimsh 0.84; a literal
    /// `-9223372036854775808` keeps its own spelling everywhere.
    #[must_use]
    pub const fn garbles_wide_min(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether `format %d`/`%i` spells `INT64_MIN` through the garbled
    /// updater ([`Self::garbles_wide_min`]): 8.5's `Tcl_AppendFormatToObj`
    /// takes the digits from a new integer object's string rep, and the sign,
    /// width and precision then apply around `8`; 8.4 formats through
    /// `sprintf`. Measured: `format %d`, `%ld`, `%lld` and `%i` give `-8`,
    /// `%05d` gives `-0008` and `%.3d` gives `-008` on tclsh 8.5.19, and the
    /// digits on 8.4.20 and 8.6.18.
    #[must_use]
    pub const fn format_garbles_wide_min(self) -> bool {
        matches!(self, Self::V8_5)
    }

    /// Whether a double read (`Tcl_GetDoubleFromObj`) of a held integer parses
    /// its string rep: 8.4's `SetDoubleFromAny` `strtod`s the spelling, 8.5
    /// widens the held integer. So a computed `INT64_MIN` reads as the `-8`
    /// it is spelled ([`Self::garbles_wide_min`]) while a literal one an
    /// integer read has cached keeps its digits. Measured on tclsh 8.4.20:
    /// `format %.0f` and `binary format d` give `-8`, and `lsort -real [list
    /// $n -9]` gives `-9 -8`, for a computed `$n`, and the digits for a
    /// literal after `lsort -integer [list $n]`; 8.5.19 gives the digits
    /// and `-8 -9` for both.
    #[must_use]
    pub const fn double_reads_int_spelling(self) -> bool {
        matches!(self, Self::V8_4)
    }

    /// Whether the core implements `namespace path` (introduced in Tcl 8.5).
    #[must_use]
    pub const fn has_namespace_path(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether `return` keeps its options in a dictionary (TIP 90, Tcl 8.5):
    /// `-level`, `-options` and any other pair are accepted. 8.4 reads its
    /// words as `-code`/`-errorinfo`/`-errorcode` pairs while two remain and
    /// rejects any other name.
    #[must_use]
    pub const fn has_return_options_dictionary(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether an `expr` operator subexpression whose operands are all
    /// literals is folded at compile time, so its error is a fold failure:
    /// raised where the subexpression is evaluated, with `errorInfo` already
    /// holding the message (`invoked from within` the command). Measured on
    /// tclsh 8.4.20 (no folding) and 8.5.19 onward.
    #[must_use]
    pub const fn raises_folded_expr_errors(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether `subst` compiles its template into the code that runs it
    /// (`Tcl_NRSubstObj`), rather than evaluating each `[…]` as a script.
    #[must_use]
    pub const fn compiles_subst(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether an error leaving a command substitution in an expression the
    /// release evaluates as it runs (`Tcl_ExprObj`) stays logged
    /// (`ERR_ALREADY_LOGGED`) through every command enclosing the
    /// expression, so none of them logs and `errorLine` keeps the line the
    /// command inside logged. 8.4's `Tcl_ExprObj` runs the expression's
    /// bytecode without the clear `Tcl_EvalObjEx` ends with
    /// (`tclExecute.c`); a procedure boundary still logs its call. Measured
    /// on tclsh 8.4.20 and 8.5.19.
    #[must_use]
    pub const fn keeps_expression_substitution_errors_logged(self) -> bool {
        matches!(self, Self::V8_4)
    }

    /// Whether the error a completion code becomes where it cannot be taken
    /// (`invoked "break" outside of a loop`, `command returned bad code`)
    /// sets an errorCode: `TCL RESULT UNEXPECTED` at a procedure boundary,
    /// `TCL UNEXPECTED_RESULT_CODE n` at top level. Measured on tclsh 8.5.19
    /// (`NONE`) and 8.6.18.
    #[must_use]
    pub const fn has_unexpected_result_error_codes(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Tcl 8.4, 8.6.19 and 9.0.5 give each leave and leavestep callback the command's
    /// original result (bugs 2811381 and 1030133), the others what the callback
    /// before it returned. The pinned Tcl 9.1.0 release predates that patch.
    #[must_use]
    pub const fn leave_traces_keep_command_result(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_6 | Self::V9_0)
    }

    /// Whether a script evaluated in a procedure's frame compiles `lappend`
    /// with one value to the instruction a procedure body gets, which stores
    /// without firing a read trace (`TclCompileLappendCmd`, 9.1's
    /// `EnvHasLVT`). Before, only a procedure body does. Measured on tclsh
    /// 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.
    #[must_use]
    pub const fn evaluated_scripts_compile_lappend(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// Whether an error from an `enter` or `leave` execution trace adds an
    /// `(enter trace on "cmd")` frame (`TEOV_RunEnterTraces`, 8.6). Measured on
    /// tclsh 8.5.19 and 8.6.19.
    #[must_use]
    pub const fn has_execution_trace_error_frames(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether the command whose execution trace failed is logged too. 9.0.5
    /// and 9.1.0 leave it out; 8.6.19 logs it again (`ERR_STACK_LOGGED`).
    #[must_use]
    pub const fn logs_command_of_failed_execution_trace(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5 | Self::V8_6)
    }

    /// How a math function called with too few arguments says so: `too
    /// few` through 8.5, `not enough` from 8.6.
    #[must_use]
    pub const fn math_arity_shortfall(self) -> &'static str {
        if matches!(self, Self::V8_4 | Self::V8_5) {
            "too few arguments"
        } else {
            "not enough arguments"
        }
    }

    /// Whether `srand` of a non-integer reports the conversion error. 9.0's
    /// `ExprSrandFunc` converts with a NULL interpreter, so the error is
    /// empty with errorCode `NONE`. Measured on tclsh 8.6.18 and 9.0.4.
    #[must_use]
    pub const fn srand_reports_conversion_error(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5 | Self::V8_6)
    }

    /// Whether builtins set the errorCode `TCL <family> <detail> …`. 8.4's
    /// sources set no `TCL` code; 8.5's set `TCL LOOKUP` for the kinds
    /// [`Self::has_lookup_error_code`] lists, `TCL VALUE NUMBER`, `TCL
    /// IDELETE` and `TCL API_ABUSE`, and none of `TCL WRONGARGS`, `TCL PARSE`,
    /// `TCL UPVAR` or the other `TCL VALUE` codes, which 8.6 adds. Measured:
    /// `catch set`, `expr {1 +}`, `lindex {a} x` and an `upvar` onto an
    /// existing local leave `NONE` on tclsh 8.4.20 and 8.5.19.
    #[must_use]
    pub fn has_tcl_error_code(self, family: &str, detail: Option<&str>) -> bool {
        match self {
            Self::V8_4 => false,
            Self::V8_5 => match (family, detail) {
                ("LOOKUP", Some(kind)) => self.has_lookup_error_code(kind),
                ("VALUE", Some("NUMBER")) | ("IDELETE" | "API_ABUSE", _) => true,
                _ => false,
            },
            Self::V8_6 | Self::V9_0 | Self::V9_1 => true,
        }
    }

    const fn has_tcloo_delegates(self) -> bool {
        matches!(self, Self::V9_0 | Self::V9_1)
    }

    /// The number in the `::oo::ObjN` namespace of the first object a script
    /// creates: `TclOO`'s own objects take the ones before it.
    #[must_use]
    pub const fn first_tcloo_object(self) -> u64 {
        if self.has_tcloo_delegates() { 20 } else { 11 }
    }

    /// The `::oo::ObjN` namespaces that creating a class takes: from 9.0 its
    /// delegate for class methods is an object too.
    #[must_use]
    pub const fn tcloo_objects_per_class(self) -> u64 {
        if self.has_tcloo_delegates() { 2 } else { 1 }
    }

    /// Whether a failed lookup of `kind` carries `TCL LOOKUP <kind> …`. 8.5
    /// sets it for an ensemble, index, namespace, alias, package, channel,
    /// interpreter, encoding, array search or variable lookup, and not for a
    /// command, dictionary key or variable name, which 8.6 adds everywhere
    /// (8.5 already sets the first for [`Self::tags_find_command_errors`] and
    /// the second for a nested dictionary path, which this does not single
    /// out). Measured:
    /// `dict get {a 1} b` and `upvar 0 nosuch::x y` leave `NONE` on tclsh
    /// 8.5.19 and set `TCL LOOKUP DICT b` and `TCL LOOKUP VARNAME
    /// nosuch::x` on 8.6.18.
    #[must_use]
    pub fn has_lookup_error_code(self, kind: &str) -> bool {
        match self {
            Self::V8_4 => false,
            Self::V8_5 => matches!(
                kind,
                "SUBCOMMAND"
                    | "INDEX"
                    | "NAMESPACE"
                    | "ALIAS"
                    | "PACKAGE"
                    | "ENSEMBLE"
                    | "CHANNEL"
                    | "VARIABLE"
                    | "INTERP"
                    | "ENCODING"
                    | "ELEMENT"
                    | "ARRAYSEARCH"
            ),
            Self::V8_6 | Self::V9_0 | Self::V9_1 => true,
        }
    }

    /// Whether `Tcl_FindCommand`'s own miss (`unknown command "…"`) and
    /// `namespace origin`'s carry `TCL LOOKUP COMMAND …`, which 8.5 sets
    /// before the dispatcher's `invalid command name` does.
    #[must_use]
    pub fn tags_find_command_errors(self) -> bool {
        self != Self::V8_4
    }

    /// Whether an operand `expr` cannot use carries `ARITH DOMAIN <desc>`
    /// (8.5). Measured: `expr {"x" + 1}` leaves `NONE` on tclsh 8.4.20.
    #[must_use]
    pub const fn has_illegal_operand_error_codes(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether a floating-point `expr` result that is infinite or NaN is an
    /// error, as is a division by a zero double (8.4's
    /// `TclExprFloatError`); later releases return `Inf`. Measured: `expr
    /// {1e308 * 10}` is `floating-point value too large to represent` and
    /// `expr {1.0 / 0}` `divide by zero` on tclsh 8.4.20, `Inf` from 8.5.19.
    #[must_use]
    pub const fn raises_float_range_errors(self) -> bool {
        matches!(self, Self::V8_4)
    }

    /// Whether a failed variable trace keeps its callback's errorInfo and
    /// adds a `(write trace on "x")` frame (`TclCallVarTraces`, 8.5). 8.4's
    /// `CallVarTraces` resets the result to `can't set "x": <message>`, so
    /// errorInfo starts again from that message. Measured on tclsh 8.4.20
    /// and 8.5.19.
    #[must_use]
    pub const fn has_var_trace_error_frames(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether the bytecode compiler emits only the wide (4-byte operand)
    /// instruction forms, which then drop their width suffix (`invokeStk`,
    /// `loadScalar`). Tcl 9.1's `tclCompile.h` marks every one-byte form
    /// `DEPRECATED_OPCODE`; measured in `-errorstack` and
    /// `tcl::unsupported::disassemble` on tclsh 9.1.0.
    #[must_use]
    pub const fn emits_wide_instructions_only(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// Tcl 8.4 reads `lindex`'s index from the stack. Tcl 8.5 uses an
    /// immediate only for a non-negative integer, before from-end indices
    /// were encoded as negative immediates.
    #[must_use]
    pub const fn compiles_lindex_immediate(self, index: i32) -> bool {
        match self {
            Self::V8_4 => false,
            Self::V8_5 => index >= 0,
            _ => true,
        }
    }

    /// Tcl 8.4 and 8.5 only compile `list` inside procedure bodies.
    #[must_use]
    pub const fn compiles_list_outside_procedure(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// `info exists` uses an ordinary command invocation in Tcl 8.4.
    #[must_use]
    pub const fn compiles_info_exists(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether a compiled `continue` in the step of a `for` continues the loop
    /// around it. In 8.4 the range of the step, which has no `continue` target,
    /// ends the search, so the completion leaves the whole script.
    #[must_use]
    pub const fn for_step_continues_outer_loop(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Tcl 9.1's `TclCompileForCmd` omits a next clause containing only Tcl
    /// whitespace. Earlier releases compile it as an empty script.
    #[must_use]
    pub const fn omits_blank_for_next_clause(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// Does a compiled `tailcall` push the current namespace (`nsCurrent`)
    /// in the command word's place? 9.1's `TclCompileTailcallCmd` does
    /// (`OP(NS_CURRENT)`, `generic/tclCompCmdsSZ.c`); earlier releases push
    /// the `tailcall` word itself.
    #[must_use]
    pub const fn tailcall_pushes_namespace(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// Is `array` an ensemble of `::tcl::array::*` commands? From 8.6
    /// (`TclInitArrayCmd`, `generic/tclVar.c`), so a subcommand the compiler
    /// does not compile invokes its implementation command
    /// (`TclCompileEnsemble`); 8.5's `array` is one command.
    #[must_use]
    pub const fn has_array_ensemble(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether the compiler ends with a peephole pass (`TclOptimizeBytecode`,
    /// 8.6), which blanks a pushed value that is popped at once and drops
    /// code nothing reaches.
    #[must_use]
    pub const fn optimises_bytecode(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether a `break` or `continue` in a compiled loop jumps to its target
    /// (8.6). Earlier releases raise it with an instruction of its own.
    #[must_use]
    pub const fn compiles_loop_escape_jumps(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether `linsert` at a literal index compiles to list ranges and
    /// concatenations: 8.6, before `lreplace4`.
    #[must_use]
    pub const fn splices_linsert(self) -> bool {
        matches!(self, Self::V8_6)
    }

    /// Whether a compiled `catch` leaves its result above its return code, so
    /// that storing the result needs no `reverse`.
    #[must_use]
    pub const fn leaves_catch_result_on_top(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// Whether a compiled `dict update` brings up its keys with `swap` where
    /// earlier releases use `reverse 2`.
    #[must_use]
    pub const fn swaps_dict_update_keys(self) -> bool {
        matches!(self, Self::V9_1)
    }

    /// Whether a compiled `foreach` keeps its lists and its count in locals of
    /// the compiler's own and tests `foreach_step4` at the top of the loop. 8.6
    /// keeps them on the stack and steps at the bottom.
    #[must_use]
    pub const fn keeps_foreach_state_in_locals(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether a literal scalar name outside the local table compiles to
    /// `loadScalarStk`, `storeScalarStk` and `incrScalarStk`. 8.6 compiles it
    /// to the general `loadStk` family.
    #[must_use]
    pub const fn compiles_scalar_stack_ops(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether a procedure called through an alias names the alias in its
    /// usage message (`TclInitRewriteEnsemble`, from 8.5); 8.4 names the
    /// procedure.
    #[must_use]
    pub const fn alias_usage_names_alias(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Does the compiler name an ensemble subcommand's implementation in an
    /// `invokeReplace`? From 8.6 (`CompileToInvokedCommand`,
    /// `generic/tclEnsemble.c`); before it an ensemble subcommand with no
    /// compiler of its own is a plain invocation.
    #[must_use]
    pub const fn has_invoke_replace(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Tcl 8.6 and later compile two expanded `list` words to `listConcat`.
    #[must_use]
    pub const fn compiles_expanded_list_concat(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether an error's `(file "…" line N)` frame marks a path cut at 150
    /// bytes with `...`. 8.4 cuts it silently (`%.150s`, `tclIOUtil.c`).
    #[must_use]
    pub const fn marks_truncated_file_path(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether `return`'s own option errors (`bad completion code`, `bad -level
    /// value`, an `-options` value that is not a dictionary) set `TCL RESULT
    /// ILLEGAL_…` errorCode words. Measured on tclsh 8.5.19 and 8.6.18: they
    /// arrive at 8.6; earlier releases leave `NONE`.
    #[must_use]
    pub const fn has_return_option_error_codes(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether `return -options` rejects an odd-sized list. 8.5 merges its
    /// complete pairs and ignores the last word; 8.6 rejects it.
    #[must_use]
    pub const fn rejects_odd_return_options(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Whether `package` requirements are TIP 268 ranges (`min-max`, `min-`)
    /// and `-exact` is spelled `exactly V` in diagnostics. 8.4 reads a
    /// requirement as one bare version, rejecting `1-2` as a bad version.
    #[must_use]
    pub const fn has_package_requirement_ranges(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether a failed `package ifneeded` loader names its package and
    /// selected version in `errorInfo`. Tcl 8.4 uses the generic
    /// `("package ifneeded" script)` frame; 8.5 and later include both.
    #[must_use]
    pub const fn has_named_package_loader_error_frame(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Whether a package unknown callback's direct provide wins over a
    /// newly registered ifneeded script. Tcl 8.4 and 8.5 stop discovery as
    /// soon as the callback provides; Tcl 8.6 and later still select a loader.
    #[must_use]
    pub const fn unknown_provide_preempts_ifneeded(self) -> bool {
        matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// The `errorCode` words a `package` diagnostic sets on this release, or
    /// `None` where C leaves `errorCode` at `NONE`. Measured on tclsh 8.4.20
    /// through 9.1.0: the `TCL PACKAGE` and `TCL VALUE VERSION…` families
    /// arrive at 8.6, `package present`'s lookup code at 8.5.
    #[must_use]
    pub const fn package_error_code(
        self,
        diagnostic: PackageDiagnostic,
    ) -> Option<&'static [&'static str]> {
        let structured = match diagnostic {
            PackageDiagnostic::NotPresent => !matches!(self, Self::V8_4),
            _ => !matches!(self, Self::V8_4 | Self::V8_5),
        };
        if structured {
            Some(diagnostic.error_code_words())
        } else {
            None
        }
    }

    /// Whether `rename` sets a structured `errorCode` for a missing source
    /// (`TCL LOOKUP COMMAND <name>`) and a taken destination
    /// (`TCL OPERATION RENAME TARGET_EXISTS`). Measured on tclsh 8.4.20
    /// through 9.1.0: both arrive at 8.6, earlier releases leave `NONE`.
    #[must_use]
    pub fn has_rename_error_codes(self) -> bool {
        self.has_tcl_error_code("LOOKUP", Some("COMMAND"))
    }

    /// Whether this release exposes TIP 348 structured error stacks.
    ///
    /// Tcl 8.6 introduced both `info errorstack` and the `-errorstack` return
    /// option. Keeping the release boundary here lets every runtime and
    /// completion adapter consume the same dialect fact.
    #[must_use]
    pub fn has_error_stack(self) -> bool {
        matches!(self, Self::V8_6 | Self::V9_0 | Self::V9_1)
    }

    /// One past the last byte of the failing command the frame of a parse
    /// error quotes, given C's `parsePtr->term` and the length of the script,
    /// both offsets in that script.
    ///
    /// 8.6 and later quote through the construct that failed
    /// (`Tcl_LogCommandInfo(…, term + 1 - commandStart)`). 8.4 and 8.5 quote
    /// `commandSize` bytes, which on a parse error runs to the end of the
    /// script, less the last byte where that byte is the construct itself
    /// (`TclEvalEx`, `TclCompileScript`). Measured on tclsh 8.4.20 through
    /// 9.1.0: `set y "a"b; puts hi` quotes `set y "a"b` from 8.6 and the whole
    /// script before it, and `set y [` quotes `set y [` from 8.6 and `set y `
    /// before it.
    #[must_use]
    pub const fn parse_error_frame_end(self, term: usize, script_len: usize) -> usize {
        let through = term.saturating_add(1);
        if !matches!(self, Self::V8_4 | Self::V8_5) {
            if through < script_len {
                through
            } else {
                script_len
            }
        } else if through == script_len {
            term
        } else {
            script_len
        }
    }

    /// Whether this release tags a `wrong # args` usage error
    /// (`Tcl_WrongNumArgs`) and a malformed list (`TclFindElement`) with a
    /// `TCL …` error code. 8.4 and 8.5 set none, so `$errorCode` is `NONE`.
    #[must_use]
    pub fn tags_usage_error_codes(self) -> bool {
        self.has_tcl_error_code("WRONGARGS", None)
    }

    /// Whether a builtin raising errorCode `code` leaves it under this
    /// release: any code but a `TCL …` one the release does not set yet
    /// ([`Self::has_tcl_error_code`]).
    #[must_use]
    pub fn sets_error_code(self, code: &[u8]) -> bool {
        let mut words = code
            .split(u8::is_ascii_whitespace)
            .filter(|w| !w.is_empty());
        if words.next() != Some(b"TCL") {
            return true;
        }
        let word = |w: &[u8]| std::str::from_utf8(w).ok().map(str::to_owned);
        match words.next().and_then(word) {
            Some(family) => {
                self.has_tcl_error_code(&family, words.next().and_then(word).as_deref())
            }
            None => true,
        }
    }

    /// The `-errorcode` a builtin raising `code` leaves under this release:
    /// `NONE` for a code this release does not set yet
    /// ([`Self::sets_error_code`]), and `code` otherwise.
    #[must_use]
    pub fn release_error_code(self, code: &[u8]) -> &[u8] {
        if self.sets_error_code(code) {
            code
        } else {
            b"NONE"
        }
    }

    /// Whether this release tags an expression's parse error with a
    /// `TCL PARSE EXPR …` error code. `ParseExpr` sets one from 8.6; 8.4's
    /// and 8.5's parsers set none, so `$errorCode` is `NONE`.
    #[must_use]
    pub fn tags_expression_parse_errors(self) -> bool {
        self.has_tcl_error_code("PARSE", Some("EXPR"))
    }

    /// Whether a script this release compiles fails whole on a compile
    /// procedure's error or a parse error, so that none of it runs (8.4's
    /// `TclCompileScript`). From 8.5 a compile procedure that cannot compile
    /// a command leaves it to run, and a parse error is raised where it lies.
    #[must_use]
    pub fn compile_errors_fail_scripts(self) -> bool {
        matches!(self, Self::V8_4)
    }

    /// Whether this release parses an expression with its own
    /// recursive-descent parser (`tclParseExpr.c`), whose syntax errors read
    /// `syntax error in expression "…": <reason>` and carry no `(parsing
    /// expression …)` frame. 8.5 replaced it.
    #[must_use]
    pub fn parses_expressions_as_8_4(self) -> bool {
        matches!(self, Self::V8_4)
    }

    /// Does this release revalidate bytecode that is already running? From
    /// 8.5 every compiled command starts with `INST_START_CMD`, which checks
    /// the compile epoch and evaluates the command's source afresh when a
    /// command-table change outdated it. 8.4 checks the epoch only when
    /// bytecode is entered (`TclCompEvalObj`), so running bytecode keeps the
    /// commands it compiled until its next entry.
    #[must_use]
    pub fn revalidates_running_bytecode(self) -> bool {
        !matches!(self, Self::V8_4)
    }

    /// Does this release compile hazard-free bytecode without
    /// `INST_START_CMD`? From 8.6, `TclSetByteCodeFromAny` recompiles a
    /// script or procedure body with the markers disabled (`atCmdStart = 2`)
    /// when `IsCompactibleCompileEnv` finds no invoke, run-time eval, yield
    /// or upvar-family instruction in it, or the body is a procedure of the
    /// `::tcl` namespace (`generic/tclCompile.c`). 8.4 and 8.5 have no such
    /// pass.
    #[must_use]
    pub const fn compacts_hazard_free_bytecode(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Does this release send a jump straight to where a jump at its target
    /// goes? From 8.6, `TclOptimizeBytecode` runs `AdvanceJumps`
    /// (`generic/tclOptimize.c`). 8.4 and 8.5 have no such pass.
    #[must_use]
    pub const fn advances_jumps(self) -> bool {
        !matches!(self, Self::V8_4 | Self::V8_5)
    }

    /// Does this release **definitely** satisfy any of `requirements` — the
    /// answer `package vsatisfies [package provide Tcl] REQ ?REQ …?` gives on
    /// every build of the release line?
    ///
    /// The decided half of [`Self::satisfies_any_ternary`]: a requirement the
    /// line's builds disagree about ([`Ternary::Inert`]) is `false` here, so
    /// this never claims more than the ternary does.  A caller that needs to
    /// tell "no" from "cannot say" — every consumer that abstains — must ask
    /// the ternary.
    ///
    /// An empty `requirements` list is `false`: real `package vsatisfies`
    /// rejects it as a wrong-argument-count error, and no caller here has a
    /// meaningful "satisfies nothing" question to ask.
    #[must_use]
    pub fn satisfies_any<S: AsRef<str>>(self, requirements: &[S]) -> bool {
        self.satisfies_any_ternary(requirements) == Ternary::Yes
    }

    /// [`Self::satisfies_any`], but [`Ternary::Inert`] when the answer really
    /// does depend on a **patch level** this enum does not model.
    ///
    /// [`TclVersion`] names a release *line*, not a build: `V9_0` stands for
    /// every `9.0.x` the user might be running.  So the honest question is not
    /// "does `9.0` satisfy this requirement" but "does **every** member of the
    /// line satisfy it, **none** of them, or some" — a requirement's satisfying
    /// set is a version interval (`package(n)`: `min` … `max`), and so is a
    /// release line, so the three answers are decided by two endpoint tests
    /// plus one containment test:
    ///
    /// | line vs requirement interval | answer |
    /// |---|---|
    /// | line ⊆ requirement | [`Ternary::Yes`] |
    /// | line ∩ requirement = ∅ | [`Ternary::No`] |
    /// | otherwise | [`Ternary::Inert`] |
    ///
    /// This replaces the earlier "any bound with three components is
    /// undecidable" rule, which abstained on requirements the line's *major*
    /// alone settles.  Both directions gained precision, and both are
    /// oracle-checked — `package vsatisfies` takes the candidate version as an
    /// argument, so one interpreter answers for every line, and
    /// `tests/data/package_version_oracle.txt` pins the operator itself
    /// byte-identical on 8.6.14 and 9.0.4:
    ///
    // tclsh-proof: `package vsatisfies 8.6.14 9.0.1` → 0, and so does every
    // other 8.6.x — no member of the 8.6 line can reach a 9.0 bound.
    /// * `9.0.1` against `V8_6` was `Inert`, is now `No` — no 8.6.x reaches a
    ///   9.0 bound however the patch level lands.
    // tclsh-proof: `package vsatisfies 8.6.14 8.6-8.6` → 0 while
    // `package vsatisfies 8.6 8.6-8.6` → 1: the degenerate (`-exact`) range
    // accepts only the bound itself, so a patch release of the line fails it.
    /// * `8.6-8.6` (what `package require -exact 8.6` builds) against `V8_6`
    ///   was `Yes`, is now `Inert` — `-exact 8.6` accepts `8.6`/`8.6.0` and
    ///   rejects `8.6.14`, so which it is depends on the running build.
    ///
    /// The OR short-circuits exactly as `package vsatisfies` does: a
    /// requirement the whole line satisfies settles the test [`Ternary::Yes`]
    /// however many undecidable ones sit beside it, and `No` is only reached
    /// when every requirement is refused by every member of the line.
    ///
    /// An empty `requirements` list is [`Ternary::No`], matching
    /// [`Self::satisfies_any`].
    #[must_use]
    pub fn satisfies_any_ternary<S: AsRef<str>>(self, requirements: &[S]) -> Ternary {
        let mut undecidable = false;
        for requirement in requirements {
            match self.satisfies_ternary(requirement.as_ref()) {
                Ternary::Yes => return Ternary::Yes,
                Ternary::Inert => undecidable = true,
                Ternary::No => {}
            }
        }
        if undecidable {
            Ternary::Inert
        } else {
            Ternary::No
        }
    }

    /// One requirement of [`Self::satisfies_any_ternary`], evaluated over the
    /// whole release line rather than against a single version string.
    ///
    /// The line is the closed interval `[M.m, M.m.PATCH_CEILING]`
    /// ([`PATCH_CEILING`]); `M.m` and `M.m.0` are the same version to the
    /// comparator (trailing zero components are not significant), so the low
    /// endpoint is the line's first release.
    ///
    /// A requirement's satisfying set is an interval too, which is what makes
    /// two endpoint tests sufficient for the `Yes` / `Inert` split: if both
    /// ends of the line satisfy it, so does everything between them.  When
    /// *neither* end does, the requirement interval is either entirely outside
    /// the line or strictly inside it, and the discriminator is whether the
    /// requirement's own **min bound** — always the first version its interval
    /// admits — falls within the line.
    ///
    /// A malformed requirement is [`Ternary::No`], the same conservative
    /// reading [`version_satisfies`] takes (real Tcl raises instead).
    fn satisfies_ternary(self, requirement: &str) -> Ternary {
        let low = self.version_string();
        let high = format!("{low}.{PATCH_CEILING}");
        match (
            version_satisfies(low, requirement),
            version_satisfies(&high, requirement),
        ) {
            (true, true) => Ternary::Yes,
            (false, false) => {
                let min = requirement
                    .split_once('-')
                    .map_or(requirement, |(min, _)| min);
                if ParsedVersion::parse(min).is_some()
                    && compare_versions(min, low) != core::cmp::Ordering::Less
                    && compare_versions(min, &high) != core::cmp::Ordering::Greater
                {
                    // The requirement admits only versions inside this line —
                    // some patch releases satisfy it, the endpoints do not.
                    Ternary::Inert
                } else {
                    Ternary::No
                }
            }
            _ => Ternary::Inert,
        }
    }
}

/// The patch component standing in for "the last release this `major.minor`
/// line will ever carry", the upper endpoint
/// [`TclVersion::satisfies_ternary`] tests.
///
/// Version components compare by digit count first and are never parsed into a
/// fixed integer width ([`Segment::cmp`]), so a twenty-digit component is
/// simply larger than every component any requirement or release realistically
/// writes — including the deeper components of a four-part version
/// (`8.6.16.2` orders below `8.6.<ceiling>` at the third component).
const PATCH_CEILING: &str = "99999999999999999999";

// The package version comparator — a port of C Tcl's `generic/tclPkg.c`.
//
// One implementation, shared by the bytecode VM's `package vcompare` /
// `vsatisfies` / `require`, the language server's `pkgIndex.tcl` guard
// evaluation, and the package resolver's provider selection, so none of them
// can disagree about what a version or a requirement means.
//
// The three C functions this mirrors, and where each lands here:
//
// | `tclPkg.c`                | here                       |
// |---------------------------|----------------------------|
// | `CheckVersionAndConvert`  | [`ParsedVersion::parse`]   |
// | `CompareVersions`         | [`compare_internal`]       |
// | `RequirementSatisfied`    | [`Requirement`]            |
// | `SelectPackage` (best/best-stable loop) | [`select_package_version`] |

/// One element of a version's internal representation.
///
/// `CheckVersionAndConvert` rewrites a version into a space-separated list of
/// numbers in which every separator becomes a number of its own: `.` → `0`,
/// `a` → `-2`, `b` → `-1`.  Encoding the separator as a *number* is what makes
/// an alpha/beta release order below the dotted patch release at the same
/// position without a second comparison rule.
///
/// The numeric components are kept as **digit strings**, not integers, because
/// `CompareVersions` does not compute a numeric value either — its comment
/// says so outright:
///
/// > Rewritten to not compute a numeric value for the extracted version
/// > number, but do string comparison. Skip any leading zeros for that to
/// > work. This change breaks through the 32bit-limit on version numbers.
///
/// So a component of any length compares exactly: `package vcompare
/// 9223372036854775807 9223372036854775808` is `-1` on both interpreters, and
/// a forty-digit component still orders correctly.  Parsing into any fixed
/// integer width would collapse everything past that width into one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Segment<'v> {
    /// The `a` (alpha) separator — C's `-2`, below every other segment.
    Alpha,
    /// The `b` (beta) separator — C's `-1`.
    Beta,
    /// A numeric component, **leading zeros already stripped**, so `""` is
    /// zero and `"0005"` is held as `"5"`.  C strips them by advancing past
    /// `'0'` before measuring the run, which is also why a literal `0`
    /// component and a component that simply ran out compare equal.
    Number(&'v str),
}

/// Zero — the value a version that has run out of components compares as.
///
/// C reaches the same state by running off the end of the shorter string: the
/// leading-zero skip leaves an empty run, which then ties with a literal `0`,
/// sorts below any longer digit run, and sorts above the negative separator
/// markers via the sign shortcut.
const ZERO: Segment<'static> = Segment::Number("");

impl Segment<'_> {
    /// The `CompareVersions` per-segment rule.
    ///
    /// * A separator marker is negative in C, so it loses against any number
    ///   (the sign shortcut), and `a` (`-2`) loses to `b` (`-1`) — C compares
    ///   the two magnitudes and flips the result.
    /// * Two numbers compare by **digit count first**, then lexicographically
    ///   ("shorter string is smaller number", then `strcmp` on equal lengths).
    ///   With leading zeros stripped that is exact numeric ordering at any
    ///   width.
    fn cmp(self, other: Self) -> core::cmp::Ordering {
        use core::cmp::Ordering;
        match (self, other) {
            (Self::Alpha, Self::Alpha) | (Self::Beta, Self::Beta) => Ordering::Equal,
            (Self::Alpha, _) | (Self::Beta, Self::Number(_)) => Ordering::Less,
            (_, Self::Alpha) | (Self::Number(_), Self::Beta) => Ordering::Greater,
            (Self::Number(a), Self::Number(b)) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
        }
    }
}

/// The package-version spellings a release reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageVersionGrammar {
    /// Digits and dots.
    Numeric,
    /// Also one `a` or `b` separator.
    Prerelease,
    /// Also a `+` suffix, which takes no part in comparison.
    PrereleaseAndSuffix,
}

impl PackageVersionGrammar {
    const fn allows_prerelease(self) -> bool {
        !matches!(self, Self::Numeric)
    }

    const fn allows_plus_suffix(self) -> bool {
        matches!(self, Self::PrereleaseAndSuffix)
    }

    /// The part of `version` that takes part in comparison.
    fn compared_part(self, version: &str) -> &str {
        if self.allows_plus_suffix() {
            version
                .split_once('+')
                .map_or(version, |(prefix, _)| prefix)
        } else {
            version
        }
    }
}

/// A version in C Tcl's internal representation, plus its stability flag.
///
/// `1.2` is `[1, 0, 2]`, `1.2a1` is `[1, 0, 2, a, 1]`, `1.2.3` is
/// `[1, 0, 2, 0, 3]` — the `0`s being the segments the `.` separators inject.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion<'v> {
    /// The internal-rep segments.
    segments: Vec<Segment<'v>>,
    /// `false` when an `a` or `b` separator occurred — C Tcl's `hasunstable`,
    /// the flag `SelectPackage` uses to maintain its "best stable" candidate.
    stable: bool,
}

impl<'v> ParsedVersion<'v> {
    /// Validate and convert `string`, or `None` when it is not a well-formed
    /// version — a port of `CheckVersionAndConvert`'s TIP 268 rules:
    ///
    /// 1. the first character must be a digit;
    /// 2. every other character must be a digit, `.`, `a`, or `b`;
    /// 3. only one of `a` / `b` may occur;
    /// 4. neither `a`, `b`, nor `.` may sit next to a `.`;
    /// 5. the last character may not be a separator.
    ///
    /// When enabled by a Tcl 9 release policy, the C checker stops at a `+`
    /// suffix. The suffix remains part of the package's recorded spelling,
    /// but comparison and satisfaction use the version prefix before it.
    ///
    /// Real Tcl raises `expected version number but got "…"` where this
    /// answers `None`; every caller here turns that into the conservative
    /// static answer (unsatisfiable / unselectable) rather than a panic.
    fn parse(string: &'v str) -> Option<Self> {
        Self::parse_for(string, PackageVersionGrammar::Prerelease)
    }

    fn parse_for(string: &'v str, grammar: PackageVersionGrammar) -> Option<Self> {
        let string = grammar.compared_part(string);
        let bytes = string.as_bytes();
        if !bytes.first().is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let mut segments = Vec::new();
        let mut run_start = 0usize;
        let mut has_unstable = false;
        let mut prev = bytes[0];
        for (i, &c) in bytes.iter().enumerate().skip(1) {
            if c.is_ascii_digit() {
                prev = c;
                continue;
            }
            let separator = match c {
                b'.' => ZERO,
                b'a' if grammar.allows_prerelease() => Segment::Alpha,
                b'b' if grammar.allows_prerelease() => Segment::Beta,
                _ => return None,
            };
            // Rule 3 — a second `a`/`b`; rule 4 — a separator adjacent to a
            // `.`, or a `.` adjacent to any separator.
            if (has_unstable && c != b'.')
                || (matches!(prev, b'a' | b'b') && c == b'.')
                || prev == b'.'
            {
                return None;
            }
            has_unstable |= c != b'.';
            segments.push(number_segment(&string[run_start..i]));
            segments.push(separator);
            run_start = i + 1;
            prev = c;
        }
        // Rule 5 — a trailing separator.
        if matches!(prev, b'.' | b'a' | b'b') {
            return None;
        }
        segments.push(number_segment(&string[run_start..]));
        Some(Self {
            segments,
            stable: !has_unstable,
        })
    }

    /// A best-effort rep for a string [`Self::parse`] rejects, so the *total*
    /// [`compare_versions`] never has to invent an answer out of nothing: digit
    /// runs become segments, recognised separators become their markers, and
    /// any other character is skipped. Never used to decide satisfaction —
    /// only to order two strings that are not versions in the first place.
    fn lenient_for(string: &'v str, grammar: PackageVersionGrammar) -> Vec<Segment<'v>> {
        let string = grammar.compared_part(string);
        let bytes = string.as_bytes();
        let mut segments = Vec::new();
        let mut run_start = 0usize;
        for (i, &c) in bytes.iter().enumerate() {
            if c.is_ascii_digit() {
                continue;
            }
            let separator = match c {
                b'.' => ZERO,
                b'a' => Segment::Alpha,
                b'b' => Segment::Beta,
                _ => {
                    // Skipped entirely: close the run before it and reopen
                    // after, so `1x2` still reads as two components.
                    segments.push(number_segment(&string[run_start..i]));
                    run_start = i + 1;
                    continue;
                }
            };
            segments.push(number_segment(&string[run_start..i]));
            segments.push(separator);
            run_start = i + 1;
        }
        segments.push(number_segment(&string[run_start..]));
        segments
    }
}

/// A `package` diagnostic whose `errorCode` is release policy
/// ([`TclVersion::package_error_code`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageDiagnostic {
    /// An `ifneeded` or `package unknown` script ended with a non-error,
    /// non-ok code.
    BadResult,
    /// A loader provided a different version than the one it was selected for.
    WrongProvide,
    /// A loader returned without providing the package.
    Unprovided,
    /// A loader required the package it is providing.
    Circularity,
    /// The provided version does not satisfy the request, or a second
    /// `package provide` names another version.
    VersionConflict,
    /// No provider satisfies `package require`.
    Unfound,
    /// A word is not a valid version number.
    InvalidVersion,
    /// A requirement has more than one `-`.
    InvalidVersionRange,
    /// `package present` found nothing provided; the code words are followed
    /// by the package name.
    NotPresent,
}

impl PackageDiagnostic {
    const fn error_code_words(self) -> &'static [&'static str] {
        match self {
            Self::BadResult => &["TCL", "PACKAGE", "BADRESULT"],
            Self::WrongProvide => &["TCL", "PACKAGE", "WRONGPROVIDE"],
            Self::Unprovided => &["TCL", "PACKAGE", "UNPROVIDED"],
            Self::Circularity => &["TCL", "PACKAGE", "CIRCULARITY"],
            Self::VersionConflict => &["TCL", "PACKAGE", "VERSIONCONFLICT"],
            Self::Unfound => &["TCL", "PACKAGE", "UNFOUND"],
            Self::InvalidVersion => &["TCL", "VALUE", "VERSION"],
            Self::InvalidVersionRange => &["TCL", "VALUE", "VERSIONRANGE"],
            Self::NotPresent => &["TCL", "LOOKUP", "PACKAGE"],
        }
    }
}

/// The reason a package requirement failed Tcl's version grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequirementValidationError<'v> {
    /// A bound was not a valid package version; the borrowed value is the
    /// exact text Tcl reports.
    InvalidVersion(&'v str),
    /// More than one `-` appeared in the requirement; the borrowed value is
    /// the exact text Tcl reports.
    InvalidRange(&'v str),
}

/// Check one package version using the strict, release-agnostic parser.
/// Runtime commands for a pinned interpreter use [`validate_version_for`].
#[must_use]
pub fn validate_version(version: &str) -> bool {
    validate_version_for(version, TclVersion::V8_6)
}

/// Check one package version using a pinned Tcl release's grammar.
#[must_use]
pub fn validate_version_for(version: &str, release: TclVersion) -> bool {
    ParsedVersion::parse_for(version, release.package_version_grammar()).is_some()
}

/// Check one package requirement using the strict, release-agnostic parser.
/// An empty upper bound is valid (`min-`); a second dash is a range error.
pub fn validate_requirement(requirement: &str) -> Result<(), RequirementValidationError<'_>> {
    validate_requirement_for(requirement, TclVersion::V8_6)
}

/// Check one package requirement using a pinned Tcl release's grammar.
pub fn validate_requirement_for(
    requirement: &str,
    release: TclVersion,
) -> Result<(), RequirementValidationError<'_>> {
    if !release.has_package_requirement_ranges() {
        return validate_version_for(requirement, release)
            .then_some(())
            .ok_or(RequirementValidationError::InvalidVersion(requirement));
    }
    validate_requirement_with_grammar(requirement, release.package_version_grammar())
}

fn validate_requirement_with_grammar(
    requirement: &str,
    grammar: PackageVersionGrammar,
) -> Result<(), RequirementValidationError<'_>> {
    if grammar.allows_plus_suffix() && requirement.contains('+') {
        return ParsedVersion::parse_for(requirement, grammar)
            .is_some()
            .then_some(())
            .ok_or(RequirementValidationError::InvalidVersion(requirement));
    }
    let dash = requirement.find('-');
    let Some(dash) = dash else {
        return ParsedVersion::parse_for(requirement, grammar)
            .is_some()
            .then_some(())
            .ok_or(RequirementValidationError::InvalidVersion(requirement));
    };
    if requirement[dash + 1..].contains('-') {
        return Err(RequirementValidationError::InvalidRange(requirement));
    }
    let (minimum, maximum) = requirement.split_at(dash);
    if ParsedVersion::parse_for(minimum, grammar).is_none() {
        return Err(RequirementValidationError::InvalidVersion(minimum));
    }
    let maximum = &maximum[1..];
    if !maximum.is_empty() && ParsedVersion::parse_for(maximum, grammar).is_none() {
        return Err(RequirementValidationError::InvalidVersion(maximum));
    }
    Ok(())
}

/// A digit run as a [`Segment::Number`], with C's leading-zero skip applied so
/// `"0005"`, `"5"` compare equal and `"000"`, `"0"`, `""` all read as zero.
fn number_segment(run: &str) -> Segment<'_> {
    Segment::Number(run.trim_start_matches('0'))
}

/// Compare two internal reps, returning the ordering plus whether the deciding
/// difference was in the **first** segment (C Tcl's `isMajorPtr` out-param).
///
/// A rep shorter than the other is padded with [`ZERO`] — the exact effect of
/// the C loop running off the end of the shorter string.
fn compare_internal(a: &[Segment<'_>], b: &[Segment<'_>]) -> (core::cmp::Ordering, bool) {
    use core::cmp::Ordering;
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(ZERO);
        let y = b.get(i).copied().unwrap_or(ZERO);
        match x.cmp(y) {
            Ordering::Equal => {}
            other => return (other, i == 0),
        }
    }
    (Ordering::Equal, false)
}

/// Compare two strict package version numbers as `package vcompare` does.
/// A pinned runtime uses [`compare_versions_for`] when its release accepts
/// Tcl 9 `+` suffixes.
///
/// Trailing zero components are *not* significant (`1.2` == `1.2.0`), leading
/// zeros are not either (`0005` == `5`), and an alpha/beta release orders below
/// the release it leads up to but above the previous one (`1.2` < `1.2b1` is
/// false, `1.2` < `1.3b1` is true).  Numeric components compare exactly at any
/// width — `9223372036854775807` < `9223372036854775808` — because they are
/// never parsed into a fixed integer type.  All of it is pinned against
/// `tclsh8.6` and `tclsh9.0` in
/// `tcl-dialect/tests/package_version_oracle.rs`.
///
/// Total: a string that is not a well-formed version is compared through a
/// best-effort rep rather than raising, because callers order provider lists
/// that a recorder has already filtered and have no error channel.
#[must_use]
pub fn compare_versions(a: &str, b: &str) -> core::cmp::Ordering {
    compare_versions_for(a, b, TclVersion::V8_6)
}

/// Whether `version` is digits and single dots alone, which every release
/// reads alike.
fn is_plain(version: &str) -> bool {
    version
        .split('.')
        .all(|run| !run.is_empty() && run.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether `version` holds only digits and separators, so that both parsers
/// split it alike and [`compare_in_place`] orders it as they do.
fn splits_in_place(version: &str) -> bool {
    version
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'.' | b'a' | b'b'))
}

/// [`compare_internal`] for two versions that [split in place](splits_in_place),
/// without building either: a registry lookup compares the same few releases
/// many times.
fn compare_in_place(a: &str, b: &str) -> core::cmp::Ordering {
    let (mut a, mut b) = (Some(a), Some(b));
    while a.is_some() || b.is_some() {
        let (x, x_separator) = split_component(&mut a);
        let (y, y_separator) = split_component(&mut b);
        let order = x.cmp(y).then_with(|| x_separator.cmp(y_separator));
        if order.is_ne() {
            return order;
        }
    }
    core::cmp::Ordering::Equal
}

/// Take the next digit run and the separator after it, or [`ZERO`] past the end.
fn split_component<'v>(rest: &mut Option<&'v str>) -> (Segment<'v>, Segment<'v>) {
    let Some(text) = *rest else {
        return (ZERO, ZERO);
    };
    let end = text.bytes().position(|byte| !byte.is_ascii_digit());
    *rest = end.map(|end| &text[end + 1..]);
    let separator = match end.map(|end| text.as_bytes()[end]) {
        Some(b'a') => Segment::Alpha,
        Some(b'b') => Segment::Beta,
        _ => ZERO,
    };
    (
        number_segment(&text[..end.unwrap_or(text.len())]),
        separator,
    )
}

/// Compare package versions using a pinned Tcl release's grammar.
#[must_use]
pub fn compare_versions_for(a: &str, b: &str, release: TclVersion) -> core::cmp::Ordering {
    if splits_in_place(a) && splits_in_place(b) {
        return compare_in_place(a, b);
    }
    let grammar = release.package_version_grammar();
    let va = ParsedVersion::parse_for(a, grammar)
        .map_or_else(|| ParsedVersion::lenient_for(a, grammar), |p| p.segments);
    let vb = ParsedVersion::parse_for(b, grammar)
        .map_or_else(|| ParsedVersion::lenient_for(b, grammar), |p| p.segments);
    compare_internal(&va, &vb).0
}

/// Build an opaque key for package-version identity under a pinned Tcl release.
///
/// Valid versions that [`compare_versions_for`] considers equal produce equal keys.
/// The result is normalized version syntax, not the original Tcl spelling.
/// Callers must retain the first registered spelling
/// separately when they need to display it. Invalid versions return `None`.
#[must_use]
pub fn package_version_key_for(version: &str, release: TclVersion) -> Option<String> {
    let parsed = ParsedVersion::parse_for(version, release.package_version_grammar())?;
    let segments = &parsed.segments;
    let mut end = segments.len();
    // CompareVersions pads a shorter rep with zero segments, so trailing
    // `.0` components do not affect identity. Keep alpha/beta markers intact.
    while end >= 3 && segments[end - 1] == Segment::Number("") && segments[end - 2] == ZERO {
        end -= 2;
    }
    let prefix_len = if release.package_version_grammar().allows_plus_suffix() {
        version.find('+').unwrap_or(version.len())
    } else {
        version.len()
    };
    let mut key = String::with_capacity(prefix_len);
    for (index, segment) in segments[..end].iter().enumerate() {
        match segment {
            Segment::Number(digits) if index % 2 == 0 => {
                if digits.is_empty() {
                    key.push('0');
                } else {
                    key.push_str(digits);
                }
            }
            Segment::Number(_) => key.push('.'),
            Segment::Alpha => key.push('a'),
            Segment::Beta => key.push('b'),
        }
    }
    Some(key)
}

/// Whether `version` is a **stable** release — i.e. carries no `a`/`b`
/// (alpha/beta) separator. An unparseable version is not stable.
///
/// This is C Tcl's `hasunstable` flag, the input to `package prefer`'s choice
/// between the best and the best-stable candidate.
#[must_use]
pub fn version_is_stable(version: &str) -> bool {
    version_is_stable_for(version, TclVersion::V8_6)
}

/// Check package-version stability using a pinned Tcl release's grammar.
#[must_use]
pub fn version_is_stable_for(version: &str, release: TclVersion) -> bool {
    ParsedVersion::parse_for(version, release.package_version_grammar()).is_some_and(|p| p.stable)
}

/// Does the concrete strict `version` satisfy one `package vsatisfies`
/// requirement? A pinned runtime uses [`version_satisfies_for`] when its
/// release accepts Tcl 9 `+` suffixes.
///
/// The requirement forms Tcl accepts (`package(n)`, every row verified against
/// `tclsh8.6` 8.6.14 and `tclsh9.0` 9.0.4 — byte-identical):
///
/// | Written   | Means                                             | `8.6` | `9.0` |
/// |-----------|---------------------------------------------------|-------|-------|
/// | `8.5`     | `[8.5, 9)` — up to but excluding the *next major* | yes   | no    |
/// | `8.5-`    | `[8.5, ∞)`                                        | yes   | yes   |
/// | `8.5-9.0` | `[8.5, 9.0)`                                      | yes   | no    |
/// | `8.5-8.5` | exactly 8.5 (what `package require -exact` builds) | no    | no    |
///
/// Every bound that is not an exact `min-max` pair is padded with an alpha
/// segment before comparing, which is why an unstable release of the bound's
/// own version satisfies it: `package vsatisfies 1.2a1 1.2` is **1**, and so
/// is `1.2a1 1.2-1.3`. The `min == max` (exact) form is the one place that
/// padding is skipped, so `-exact 1.2` accepts `1.2` and `1.2.0` but not
/// `1.2a1`.
///
/// An ill-formed version or requirement — which real Tcl raises on — answers
/// `false`: the conservative static reading, since nothing can be shown to
/// satisfy a requirement that cannot be parsed. Nothing is trimmed first, so
/// `" 1.2"` is rejected exactly as the interpreter rejects it.
#[must_use]
pub fn version_satisfies(version: &str, requirement: &str) -> bool {
    version_satisfies_for(version, requirement, TclVersion::V8_6)
}

/// Check package-version satisfaction using a pinned Tcl release's grammar.
#[must_use]
pub fn version_satisfies_for(version: &str, requirement: &str, release: TclVersion) -> bool {
    let grammar = release.package_version_grammar();
    let Some(have) = ParsedVersion::parse_for(version, grammar) else {
        return false;
    };
    Requirement::parse(requirement, grammar).accepts(&have.segments)
}

/// Whether a package version returned by an `ifneeded` loader is accepted
/// for the selected loader and original request under a pinned Tcl release.
///
/// Tcl 8.4 accepts any provided version that satisfies the request (or any
/// version for an unconstrained request). From 8.5, the loader must provide
/// the version that was selected, even when another version would satisfy the
/// original request.
#[must_use]
pub fn package_loader_version_matches_for(
    provided: &str,
    selected: &str,
    requirement: Option<&str>,
    exact: bool,
    release: TclVersion,
) -> bool {
    if release.has_package_requirement_ranges() {
        return compare_versions_for(provided, selected, release) == core::cmp::Ordering::Equal;
    }
    let Some(requirement) = requirement else {
        return true;
    };
    if exact {
        return version_matches_exact_for(provided, requirement, release);
    }
    version_satisfies_for(provided, requirement, release)
}

/// Check exact package-version equality using a pinned Tcl release's grammar.
/// This keeps `package require -exact` from encoding a version containing a
/// Tcl 9 `+` suffix as an ambiguous textual range.
#[must_use]
pub fn version_matches_exact_for(version: &str, requested: &str, release: TclVersion) -> bool {
    let grammar = release.package_version_grammar();
    let Some(version) = ParsedVersion::parse_for(version, grammar) else {
        return false;
    };
    let Some(requested) = ParsedVersion::parse_for(requested, grammar) else {
        return false;
    };
    compare_internal(&version.segments, &requested.segments).0 == core::cmp::Ordering::Equal
}

/// One `package require` requirement, parsed once to be tested against any
/// number of candidates.
enum Requirement<'r> {
    /// A malformed requirement, which nothing satisfies.
    Never,
    /// The no-dash arm, a simple version. It is padded with an alpha segment,
    /// and the candidate must be equal or greater *without* the difference
    /// landing in the major component — which is what bounds a bare `X.Y` at
    /// the next major without naming an upper bound.
    Bare(Vec<Segment<'r>>),
    /// `min-` — open-ended above, `min` padded.
    From(Vec<Segment<'r>>),
    /// `v-v` — the exact form. Compared unpadded, so an alpha/beta release of
    /// `v` does *not* satisfy it.
    Exactly(Vec<Segment<'r>>),
    /// `min-max`, both padded.
    Within(Vec<Segment<'r>>, Vec<Segment<'r>>),
}

impl<'r> Requirement<'r> {
    fn parse(requirement: &'r str, grammar: PackageVersionGrammar) -> Self {
        let Some((lo, hi)) = requirement.split_once('-') else {
            return Self::padded(requirement, grammar).map_or(Self::Never, Self::Bare);
        };
        // Tcl 8 checks the whole range before splitting it. Tcl 9's version
        // conversion stops at `+` for each endpoint, so dashes after a suffix
        // belong to that ignored suffix rather than making the upper endpoint
        // a second range.
        if !grammar.allows_plus_suffix() && hi.contains('-') {
            return Self::Never;
        }
        Self::range(lo, (!hi.is_empty()).then_some(hi), grammar)
    }

    /// The `min-max` arm, taking the two bounds rather than the string that
    /// spells them — so a caller holding a window already split in two
    /// ([`version_in_any_window`]) does not have to `format!` it back together
    /// only for this to split it again.
    fn range(lo: &'r str, hi: Option<&'r str>, grammar: PackageVersionGrammar) -> Self {
        use core::cmp::Ordering;
        let Some(min) = Self::padded(lo, grammar) else {
            return Self::Never;
        };
        let Some(hi) = hi else {
            return Self::From(min);
        };
        let Some(max) = Self::padded(hi, grammar) else {
            return Self::Never;
        };
        let (bare_min, bare_max) = (&min[..min.len() - 1], &max[..max.len() - 1]);
        if compare_internal(bare_min, bare_max).0 == Ordering::Equal {
            return Self::Exactly(bare_min.to_vec());
        }
        Self::Within(min, max)
    }

    /// `version`'s segments and the alpha segment that pads a bound.
    fn padded(version: &'r str, grammar: PackageVersionGrammar) -> Option<Vec<Segment<'r>>> {
        let mut segments = ParsedVersion::parse_for(version, grammar)?.segments;
        segments.push(Segment::Alpha);
        Some(segments)
    }

    fn accepts(&self, have: &[Segment<'_>]) -> bool {
        use core::cmp::Ordering;
        match self {
            Self::Never => false,
            Self::Bare(min) => match compare_internal(have, min) {
                (Ordering::Equal, _) => true,
                (order, is_major) => order == Ordering::Greater && !is_major,
            },
            Self::From(min) => compare_internal(have, min).0 != Ordering::Less,
            Self::Exactly(version) => compare_internal(version, have).0 == Ordering::Equal,
            Self::Within(min, max) => {
                compare_internal(min, have).0 != Ordering::Greater
                    && compare_internal(have, max).0 == Ordering::Less
            }
        }
    }
}

/// Whether `version` falls in any of the half-open `windows`, each given as
/// its `(from, until)` bounds — [`version_satisfies`] against `"from-until"`
/// (or `"from-"` for an open window), without spelling that requirement out.
///
/// The spec-surface gate asks this on every registry lookup, once per
/// authored availability row, and it used to `format!` the requirement string
/// and re-parse `version` for each one. Both are gone: the candidate is
/// converted once for the whole list and each bound is read where it already
/// sits (issue #2021, where the registry's version parsing showed up in the
/// workspace-scan profile).
///
/// An empty `windows` is "no window", so `false` — the "admits everything"
/// reading belongs to the caller that knows an empty list means unrestricted.
#[must_use]
pub fn version_in_any_window(version: &str, windows: &[(&str, Option<&str>)]) -> bool {
    if is_plain(version)
        && windows
            .iter()
            .all(|&(from, until)| is_plain(from) && until.is_none_or(is_plain))
    {
        return windows
            .iter()
            .any(|&(from, until)| in_plain_window(version, from, until));
    }
    let Some(have) = ParsedVersion::parse(version) else {
        return false;
    };
    windows.iter().any(|&(from, until)| {
        Requirement::range(from, until, PackageVersionGrammar::Prerelease).accepts(&have.segments)
    })
}

/// [`Requirement::range`] between [plain](is_plain) versions. Its alpha
/// padding only admits or excludes pre-releases of a bound, so it changes
/// nothing here.
fn in_plain_window(version: &str, from: &str, until: Option<&str>) -> bool {
    match until {
        Some(until) if compare_in_place(from, until).is_eq() => {
            compare_in_place(version, from).is_eq()
        }
        until => {
            compare_in_place(version, from).is_ge()
                && until.is_none_or(|until| compare_in_place(version, until).is_lt())
        }
    }
}

/// The `VERSION-VERSION` word Tcl 8.5 and later pass to a package discovery
/// callback for `package require -exact NAME VERSION`.
///
/// Use the explicit exact-match helpers for selection. A Tcl 9 version suffix
/// can contain a dash, so interpreting the callback word as a new requirement
/// may lose the original exact request.
#[must_use]
pub fn exact_requirement(version: &str) -> String {
    format!("{version}-{version}")
}

/// Emit the validated requirement words appended to Tcl's package unknown
/// callback after its package name. Tcl 8.4 passes an empty version for an
/// unconstrained request and spells exactness as a separate `-exact` word.
/// TIP 268 supplies a default `0-` range and represents exactness as one range.
pub fn package_unknown_requirements(
    requirements: &[impl AsRef<[u8]>],
    exact: bool,
    release: TclVersion,
    mut emit: impl FnMut(&[u8]),
) {
    match requirements {
        [] => emit(if release.has_package_requirement_ranges() {
            b"0-"
        } else {
            b""
        }),
        [version] if exact => {
            let version = version.as_ref();
            if release.has_package_requirement_ranges() {
                let range = exact_requirement(&String::from_utf8_lossy(version));
                emit(range.as_bytes());
            } else {
                emit(version);
                emit(b"-exact");
            }
        }
        requirements => {
            for requirement in requirements {
                emit(requirement.as_ref());
            }
        }
    }
}

/// Which of the two best candidates `package require` takes — C Tcl's
/// `package prefer` interpreter state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PackagePrefer {
    /// Take the highest acceptable version, stable or not.
    Latest,
    /// Take the highest acceptable **stable** version, falling back to the
    /// highest acceptable version when nothing acceptable is stable.
    ///
    /// C Tcl's default (`tclsh8.6` and `tclsh9.0` both answer `stable` to a
    /// bare `package prefer`), unless `TCL_PKG_PREFER_LATEST` is set in the
    /// environment.
    #[default]
    Stable,
}

/// The index of the `package ifneeded` candidate `package require` would
/// select from `available` — a port of `SelectPackage`'s scan.
///
/// * A candidate whose version does not parse is skipped, exactly as
///   `SelectPackage` skips one `CheckVersionAndConvert` rejects.
/// * With a non-empty `requirements`, a candidate must satisfy **at least
///   one** of them (`SomeRequirementSatisfied` — the requirement list is an
///   OR, so `package require widget 1.2 2.0` accepts either range).
/// * An empty `requirements` accepts every candidate. This is the
///   *unconstrained* `package require NAME`, which still picks the best
///   version — not the first registered one.
/// * Two candidates with equal versions keep the **earlier** index, because C
///   replaces its running best only on a strictly greater version.
///
/// Returns `None` when nothing is acceptable — the `can't find package NAME …`
/// error case.
#[must_use]
pub fn select_package_version<S: AsRef<str>>(
    available: &[S],
    requirements: &[&str],
    prefer: PackagePrefer,
) -> Option<usize> {
    select_package_version_for(available, requirements, prefer, TclVersion::V8_6)
}

/// Select a package provider using a pinned Tcl release's grammar.
#[must_use]
pub fn select_package_version_for<S: AsRef<str>>(
    available: &[S],
    requirements: &[&str],
    prefer: PackagePrefer,
    release: TclVersion,
) -> Option<usize> {
    use core::cmp::Ordering;
    let grammar = release.package_version_grammar();
    let requirements: Vec<Requirement<'_>> = requirements
        .iter()
        .map(|requirement| Requirement::parse(requirement, grammar))
        .collect();
    let mut best: Option<(usize, Vec<Segment<'_>>)> = None;
    let mut best_stable: Option<(usize, Vec<Segment<'_>>)> = None;
    for (i, candidate) in available.iter().enumerate() {
        let Some(parsed) = ParsedVersion::parse_for(candidate.as_ref(), grammar) else {
            continue;
        };
        if !requirements.is_empty()
            && !requirements
                .iter()
                .any(|requirement| requirement.accepts(&parsed.segments))
        {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(_, b)| compare_internal(&parsed.segments, b).0 == Ordering::Greater)
        {
            best = Some((i, parsed.segments.clone()));
        }
        if !parsed.stable {
            continue;
        }
        if best_stable
            .as_ref()
            .is_none_or(|(_, b)| compare_internal(&parsed.segments, b).0 == Ordering::Greater)
        {
            best_stable = Some((i, parsed.segments));
        }
    }
    match prefer {
        PackagePrefer::Stable => best_stable.or(best),
        PackagePrefer::Latest => best,
    }
    .map(|(i, _)| i)
}

/// Select an ifneeded provider that exactly matches a requested package
/// version using a pinned Tcl release's grammar.
#[must_use]
pub fn select_package_version_exact_for<S: AsRef<str>>(
    available: &[S],
    requested: &str,
    release: TclVersion,
) -> Option<usize> {
    let grammar = release.package_version_grammar();
    let requested = ParsedVersion::parse_for(requested, grammar)?;
    available.iter().enumerate().find_map(|(index, candidate)| {
        let candidate = ParsedVersion::parse_for(candidate.as_ref(), grammar)?;
        (compare_internal(&candidate.segments, &requested.segments).0 == core::cmp::Ordering::Equal)
            .then_some(index)
    })
}

/// A three-valued behaviour policy, so a non-Tcl profile (`f5-bigip`) and
/// the permissive unknown-dialect fallback are **inert** — "no opinion" —
/// rather than silently defaulted to one of the real behaviours
/// (dialect-profile-model.md §11.1). Consumers short-circuit on
/// [`Ternary::Inert`] instead of guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ternary {
    /// The behaviour applies (e.g. leading-zero integers read as octal).
    Yes,
    /// The behaviour does not apply (e.g. Tcl 9.x dropped bare-leading-zero
    /// octal, TIP 114/472).
    No,
    /// No opinion — the profile is not a Tcl runtime, or is the permissive
    /// unknown-dialect sink. Validators and const-folders abstain.
    Inert,
}

impl From<bool> for Ternary {
    /// A decided boolean as a [`Ternary`] — the inverse of
    /// [`Ternary::as_bool`], never producing [`Ternary::Inert`].
    fn from(value: bool) -> Self {
        if value { Self::Yes } else { Self::No }
    }
}

impl Ternary {
    /// The policy as an `Option<bool>`: `Inert` is `None`, so callers that
    /// already model "undecided" as `None` (the expr const-folder's octal
    /// input) consume it directly.
    #[must_use]
    pub fn as_bool(self) -> Option<bool> {
        match self {
            Self::Yes => Some(true),
            Self::No => Some(false),
            Self::Inert => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RequirementValidationError, StringCharacterModel, TclVersion, Ternary, exact_requirement,
        validate_requirement, validate_version,
    };

    #[test]
    fn lset_appends_at_the_length_from_8_6() {
        for v in [TclVersion::V8_4, TclVersion::V8_5] {
            assert!(!v.lset_appends_at_length(), "{v:?}");
            assert_eq!(TclVersion::lset_appends_at_length_for(Some(v)), Some(false));
        }
        for v in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
            assert!(v.lset_appends_at_length(), "{v:?}");
            assert_eq!(TclVersion::lset_appends_at_length_for(Some(v)), Some(true));
        }
    }

    /// `set p 1; set y "a"b; puts hi` (term 17, the `b`) and `set y [`
    /// (term 6, the last byte), measured on tclsh 8.4.20 through 9.1.0.
    #[test]
    fn a_parse_error_frame_ends_at_the_term_from_8_6() {
        let extra = "set p 1; set y \"a\"b; puts hi";
        for (v, want) in [
            (TclVersion::V8_4, extra.len()),
            (TclVersion::V8_5, extra.len()),
            (TclVersion::V8_6, 18),
            (TclVersion::V9_0, 18),
            (TclVersion::V9_1, 18),
        ] {
            assert_eq!(v.parse_error_frame_end(17, extra.len()), want, "{v:?}");
        }
        for (v, want) in [
            (TclVersion::V8_4, 6),
            (TclVersion::V8_5, 6),
            (TclVersion::V8_6, 7),
            (TclVersion::V9_0, 7),
            (TclVersion::V9_1, 7),
        ] {
            assert_eq!(v.parse_error_frame_end(6, 7), want, "{v:?}");
        }
    }

    #[test]
    fn lset_append_boundary_has_no_answer_without_a_release() {
        assert_eq!(TclVersion::lset_appends_at_length_for(None), None);
    }

    #[test]
    fn regex_compile_error_prefix_is_reworded_in_9_0() {
        for v in [TclVersion::V8_4, TclVersion::V8_5, TclVersion::V8_6] {
            assert_eq!(
                v.regex_compile_error_prefix(),
                "couldn't compile regular expression pattern: "
            );
        }
        for v in [TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(
                v.regex_compile_error_prefix(),
                "cannot compile regular expression pattern: "
            );
        }
    }

    #[test]
    fn package_validation_reuses_the_version_parser() {
        assert!(validate_version("2.3a1"));
        assert!(!validate_version("2.a1"));
        assert!(!validate_version("2.3+platform"));
        assert_eq!(validate_requirement("2.1-3.2"), Ok(()));
        assert_eq!(validate_requirement("2.1-"), Ok(()));
        assert_eq!(
            validate_requirement("2.1+platform"),
            Err(RequirementValidationError::InvalidVersion("2.1+platform"))
        );
        assert_eq!(
            validate_requirement("2.1+platform-3"),
            Err(RequirementValidationError::InvalidVersion("2.1+platform"))
        );
        assert_eq!(
            validate_requirement("2.1-3.2-4.5"),
            Err(RequirementValidationError::InvalidRange("2.1-3.2-4.5"))
        );
        assert_eq!(
            validate_requirement("3.2-x.y"),
            Err(RequirementValidationError::InvalidVersion("x.y"))
        );
        assert!(!super::version_satisfies("2.1", "2.1+platform"));
        assert!(!super::version_satisfies("1.3", "1.2+-1.25"));
    }

    #[test]
    fn package_plus_suffix_policy_matches_tcl_release_lines() {
        for release in [TclVersion::V8_4, TclVersion::V8_6] {
            assert!(!release.package_version_grammar().allows_plus_suffix());
            assert!(!super::validate_version_for("1.2+platform", release));
            assert!(super::validate_requirement_for("1.2+platform", release).is_err());
            // 8.4 has no ranges and reports the whole word (tclsh 8.4.20).
            let reported = if release == TclVersion::V8_4 {
                "1-2+platform"
            } else {
                "2+platform"
            };
            assert_eq!(
                super::validate_requirement_for("1-2+platform", release),
                Err(RequirementValidationError::InvalidVersion(reported))
            );
            assert!(!super::version_satisfies_for(
                "1.2",
                "1.2+platform",
                release
            ));
        }
        for release in [TclVersion::V9_0, TclVersion::V9_1] {
            assert!(release.package_version_grammar().allows_plus_suffix());
            assert!(super::validate_version_for("1.2+platform", release));
            assert_eq!(
                super::validate_requirement_for("1.2+platform-3", release),
                Ok(())
            );
            assert_eq!(
                super::validate_requirement_for("1-2+platform", release),
                Err(RequirementValidationError::InvalidVersion("1-2+platform"))
            );
            assert!(super::version_satisfies_for("1.2", "1.2+-1.25", release));
            assert!(!super::version_satisfies_for("1.30", "1.2+-1.25", release));
            assert!(super::version_satisfies_for("1.3", "1.2+-2+x-y", release));
            assert!(!super::version_satisfies_for("1.3", "1.2+x-1.2+x", release));
            assert!(!super::version_matches_exact_for("1.3", "1.2+x", release));
            assert!(super::version_matches_exact_for("1.3", "1.3+x", release));
            assert_eq!(
                super::compare_versions_for("1.2+platform", "1.2", release),
                core::cmp::Ordering::Equal
            );
        }
    }

    /// tclsh 8.4.20 has no TIP 268: `1.2a1` is not a version there.
    #[test]
    fn prerelease_versions_start_with_tcl_8_5() {
        for release in TclVersion::ALL {
            let accepted = release != TclVersion::V8_4;
            for version in ["1.2a1", "1.2.3b4"] {
                assert_eq!(super::validate_version_for(version, release), accepted);
                assert_eq!(
                    super::validate_requirement_for(version, release).is_ok(),
                    accepted
                );
                assert_eq!(
                    super::package_version_key_for(version, release).is_some(),
                    accepted
                );
            }
            assert!(super::validate_version_for("1.2.3", release));
        }
    }

    #[test]
    fn package_version_keys_follow_pinned_compare_equivalence() {
        use super::{TclVersion as V, package_version_key_for as key};

        for (left, right, release) in [
            ("0", "0.0", V::V8_4),
            ("01.002", "1.2", V::V8_6),
            ("1.2.0", "1.2", V::V8_6),
            ("1.2a01", "1.2a1", V::V8_4),
            ("1.2a01", "1.2a1", V::V8_6),
            ("1.2b01", "1.2b1", V::V9_0),
            ("1.2+platform", "1.2+another", V::V9_0),
            ("1.2+platform", "1.2", V::V9_0),
        ] {
            assert_eq!(
                key(left, release),
                key(right, release),
                "{left} vs {right} under {release:?}"
            );
        }
        for (left, right, release) in [
            ("1.2a1", "1.2b1", V::V8_6),
            ("9223372036854775808", "9223372036854775809", V::V9_0),
        ] {
            assert_ne!(
                key(left, release),
                key(right, release),
                "{left} vs {right} under {release:?}"
            );
        }
        assert_eq!(key("1.2+platform", V::V8_6), None);
    }

    #[test]
    fn package_version_key_handles_long_leading_zero_runs() {
        use super::{TclVersion, package_version_key_for as key};

        let padded = format!("1.{}7", "0".repeat(4096));
        assert_eq!(key(&padded, TclVersion::V9_0), key("1.7", TclVersion::V9_0));
    }

    #[test]
    fn package_provider_selection_uses_the_release_suffix_policy() {
        use super::{PackagePrefer, select_package_version_for};

        let providers = ["1.1", "1.2+platform"];
        assert_eq!(
            select_package_version_for(&providers, &[], PackagePrefer::Latest, TclVersion::V8_6),
            Some(0)
        );
        assert_eq!(
            select_package_version_for(&providers, &[], PackagePrefer::Latest, TclVersion::V9_0),
            Some(1)
        );
        assert_eq!(
            super::select_package_version_exact_for(&["1.2+x", "1.3+x"], "1.2+x", TclVersion::V9_0),
            Some(0)
        );
    }

    /// The core `Tcl` provide and `[info patchlevel]` are the same build
    /// fact, so the literal in [`TclVersion::core_provided_packages`] must
    /// stay equal to [`TclVersion::patchlevel`] — except at 8.4, which
    /// provides `TCL_VERSION` (`tclsh8.4`: `package provide Tcl` → `8.4`
    /// while `info patchlevel` → `8.4.20`).
    #[test]
    fn core_package_tracks_the_patch_level() {
        for version in TclVersion::ALL {
            let core = version.core_provided_packages()[0];
            assert_eq!(core.name, "Tcl", "{version:?} must provide Tcl first");
            let expected = if version == TclVersion::V8_4 {
                version.version_string()
            } else {
                version.patchlevel()
            };
            assert_eq!(core.version, expected, "{version:?} core provide");
            assert!(
                !core.ifneeded_stub,
                "{version:?}: `package versions Tcl` is empty on every release"
            );
        }
    }

    /// The lowercase `tcl` and `tcl::oo` spellings are Tcl 9 only, and
    /// `TclOO` does not exist before 8.6 — measured on the reference
    /// interpreters (8.4.20 / 8.5.19 / 8.6.14 / 9.0.4 / 9.1b0).
    #[test]
    fn lowercase_core_spellings_are_tcl9_only() {
        let names = |v: TclVersion| -> Vec<&'static str> {
            v.core_provided_packages().iter().map(|p| p.name).collect()
        };
        // TN: 8.4/8.5 pre-provide the core alone.
        assert_eq!(names(TclVersion::V8_4), ["Tcl"]);
        assert_eq!(names(TclVersion::V8_5), ["Tcl"]);
        // TP: 8.6 gains TclOO, but neither lowercase spelling.
        assert_eq!(names(TclVersion::V8_6), ["Tcl", "TclOO"]);
        // TP: 9.x co-provides both lowercase names.
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(names(version), ["Tcl", "tcl", "TclOO", "tcl::oo"]);
        }
    }

    #[test]
    fn interpreter_packages_follow_the_release_3178() {
        let provided = |package: &str| {
            TclVersion::ALL.map(|version| version.interpreter_provides_package(package))
        };
        assert_eq!(provided("Tcl"), [true; 5]);
        assert_eq!(provided("tcl::tommath"), [false, true, true, true, true]);
        assert_eq!(provided("TclOO"), [false, false, true, true, true]);
        assert_eq!(provided("zlib"), [false, false, true, false, false]);
        assert_eq!(provided("tcl::zlib"), [false, false, false, true, true]);
        assert_eq!(provided("Tk"), [false; 5]);
    }

    #[test]
    fn from_dialect_maps_every_versioned_tcl() {
        // Tcl9.1 must resolve to a version, not `None` (which
        // silently degrades versioned folds to the dialect-invariant subset).
        assert_eq!(
            TclVersion::from_dialect(Some("tcl8.4")),
            Some(TclVersion::V8_4)
        );
        assert_eq!(
            TclVersion::from_dialect(Some("tcl8.5")),
            Some(TclVersion::V8_5)
        );
        assert_eq!(
            TclVersion::from_dialect(Some("tcl8.6")),
            Some(TclVersion::V8_6)
        );
        assert_eq!(
            TclVersion::from_dialect(Some("tcl9.0")),
            Some(TclVersion::V9_0)
        );
        assert_eq!(
            TclVersion::from_dialect(Some("tcl9.1")),
            Some(TclVersion::V9_1)
        );
        // A vendor fork whose release was measured has its own point.
        assert_eq!(
            TclVersion::from_dialect(Some("f5-irules")),
            Some(TclVersion::V8_4)
        );
        // Unversioned, unknown, or a base nothing measured → None.
        assert_eq!(TclVersion::from_dialect(Some("tcl")), None);
        assert_eq!(TclVersion::from_dialect(Some("expect")), None);
        assert_eq!(TclVersion::from_dialect(None), None);
    }

    #[test]
    fn v9_1_orders_at_or_above_v9_0() {
        // A `>= V9_0` gate must include 9.1.
        assert!(TclVersion::V9_1 >= TclVersion::V9_0);
        assert!(TclVersion::V9_1 > TclVersion::V8_6);
    }

    #[test]
    fn ternary_maps_inert_to_none() {
        assert_eq!(Ternary::Yes.as_bool(), Some(true));
        assert_eq!(Ternary::No.as_bool(), Some(false));
        assert_eq!(Ternary::Inert.as_bool(), None);
    }

    /// Every row pinned against a live `package vsatisfies [package provide
    /// Tcl] REQ` on `tclsh8.6` (8.6.14) and `tclsh9.0` (9.0.4).
    #[test]
    fn version_satisfies_matches_the_interpreter() {
        use super::version_satisfies;
        // Bare `X.Y` is bounded by the next *major*, not the next minor.
        assert!(version_satisfies("8.6", "8.4"));
        assert!(version_satisfies("8.6", "8.5"));
        assert!(version_satisfies("8.6", "8.6"));
        assert!(!version_satisfies("8.6", "9"));
        assert!(!version_satisfies("9.0", "8.6"));
        assert!(version_satisfies("9.0", "9"));
        assert!(version_satisfies("9.0", "9.0"));
        // Open-ended.
        assert!(version_satisfies("8.6", "8.5-"));
        assert!(version_satisfies("9.0", "8.5-"));
        assert!(!version_satisfies("8.6", "9-"));
        assert!(version_satisfies("9.0", "9-"));
        // Explicit, half-open range.
        assert!(version_satisfies("8.6", "8.5-9.0"));
        assert!(!version_satisfies("9.0", "8.5-9.0"));
        // Patch levels compare component-wise.
        assert!(version_satisfies("8.5.2", "8.5-9.0"));
    }

    /// The tcllib `pkgIndex.tcl` head guard, both ways round.
    #[test]
    fn satisfies_any_is_the_multi_requirement_or() {
        // `package vsatisfies [package provide Tcl] 8.5 9` — true on both.
        assert!(TclVersion::V8_6.satisfies_any(&["8.5", "9"]));
        assert!(TclVersion::V9_0.satisfies_any(&["8.5", "9"]));
        // …but 8.4 satisfies neither requirement.
        assert!(!TclVersion::V8_4.satisfies_any(&["8.5", "9"]));
        // An empty requirement list is never satisfied.
        assert!(!TclVersion::V9_0.satisfies_any::<&str>(&[]));
    }

    /// The reads that build no segments agree with the ones that do.
    #[test]
    fn plain_version_reads_agree_with_the_parsed_ones() {
        let versions = [
            "0",
            "8",
            "8.0",
            "8.4",
            "08.4",
            "8.4.0",
            "8.4.20",
            "8.5",
            "8.10",
            "9",
            "9.0",
            "9.0.0.1",
            "10.2",
            "00",
            "99999999999999999999",
            "99999999999999999999.1",
        ];
        for a in versions {
            assert!(super::is_plain(a));
            let parsed = super::ParsedVersion::parse(a).expect("plain").segments;
            for b in versions {
                let other = super::ParsedVersion::parse(b).expect("plain").segments;
                assert_eq!(
                    super::compare_in_place(a, b),
                    super::compare_internal(&parsed, &other).0,
                    "{a} {b}"
                );
                for until in versions.into_iter().map(Some).chain([None]) {
                    assert_eq!(
                        super::in_plain_window(a, b, until),
                        super::Requirement::range(
                            b,
                            until,
                            super::PackageVersionGrammar::Prerelease
                        )
                        .accepts(&parsed),
                        "{a} in {b}-{until:?}"
                    );
                }
            }
        }
        for other in [
            "", ".", "8.", ".8", "8..4", "8.4a1", "8.5b2", "8.4+x", "8-9", " 8", "x",
        ] {
            assert!(!super::is_plain(other), "{other}");
        }
    }

    /// Rejected spellings are included: both parsers have to be matched.
    #[test]
    fn versions_compared_in_place_agree_with_the_parsed_ones() {
        let versions = [
            "", ".", "a", "8", "8.", ".8", "8..4", "8.4", "08.40", "8.4.0", "8a0", "8.5a0",
            "8.5a1", "8.5b1", "8.5a", "8.5a1b1", "8.5.0a0", "8.6a0", "9a0", "9b0", "9.0", "10a0",
        ];
        let segments = |version| {
            super::ParsedVersion::parse(version).map_or_else(
                || {
                    super::ParsedVersion::lenient_for(
                        version,
                        super::PackageVersionGrammar::Prerelease,
                    )
                },
                |parsed| parsed.segments,
            )
        };
        for a in versions {
            assert!(super::splits_in_place(a));
            for b in versions {
                assert_eq!(
                    super::compare_in_place(a, b),
                    super::compare_internal(&segments(a), &segments(b)).0,
                    "{a} {b}"
                );
            }
        }
        for other in ["8.4+x", "8-9", " 8", "x", "8.4c1"] {
            assert!(!super::splits_in_place(other), "{other}");
        }
    }

    /// TP — a requirement the members of a release line genuinely disagree
    /// about is undecidable, and only then.
    ///
    /// Oracle (`tclsh9.0`, `[package provide Tcl]` = 9.0.4):
    /// `vsatisfies 9.0.4 9.0.1` = 1, `vsatisfies 9.0.4 9.0.1-` = 1,
    /// `vsatisfies 9.0.4 9.0.9-` = 0 — two shipped 9.0 releases disagree, so
    /// the honest answer for the enum's `9.0` is neither.
    #[test]
    fn a_patch_level_requirement_the_line_disagrees_about_is_undecidable() {
        for requirement in ["9.0.1", "9.0.1-", "9.0-9.0.2"] {
            assert_eq!(
                TclVersion::V9_0.satisfies_any_ternary(&[requirement]),
                Ternary::Inert,
                "{requirement}"
            );
        }
    }

    /// TN — a patch-level requirement the line's *major/minor* already settles
    /// is decided, not abstained on.
    ///
    /// Oracle (`tclsh8.6`, `[package provide Tcl]` = 8.6.14): `vsatisfies
    /// 8.6.14 9.0.1` = 0, `vsatisfies 8.6.14 8.6.0` = 1 — and no 8.6.x
    /// disagrees with either, because the bound sits outside the line in one
    /// case and below all of it in the other.
    #[test]
    fn a_patch_level_requirement_outside_the_line_still_decides() {
        for requirement in ["9.0.1", "9.0.1-", "9.0.0-9.0.2", "8.7.0"] {
            assert_eq!(
                TclVersion::V8_6.satisfies_any_ternary(&[requirement]),
                Ternary::No,
                "{requirement}"
            );
        }
        for requirement in ["8.6.0", "8.6.0-", "8.5.1-", "8.6.0-8.7"] {
            assert_eq!(
                TclVersion::V8_6.satisfies_any_ternary(&[requirement]),
                Ternary::Yes,
                "{requirement}"
            );
        }
    }

    /// FP guard — the degenerate `V-V` range `package require -exact V`
    /// builds is *not* satisfied by the whole line.
    ///
    /// Oracle: `vsatisfies 8.6 8.6-8.6` = 1 but `vsatisfies 8.6.14 8.6-8.6` =
    /// 0 (the exact form is compared unpadded), so which answer a build gives
    /// depends on its patch level and the line as a whole abstains — where the
    /// old `major.minor`-only comparison answered a flat `Yes`.
    #[test]
    fn an_exact_requirement_on_the_line_abstains() {
        assert_eq!(
            TclVersion::V8_6.satisfies_any_ternary(&[exact_requirement("8.6")]),
            Ternary::Inert,
        );
        // …while an exact requirement naming a *different* line is still a
        // decided `No`.
        assert_eq!(
            TclVersion::V8_6.satisfies_any_ternary(&[exact_requirement("9.0")]),
            Ternary::No,
        );
        // TP — an exact requirement naming one patch release of this line is
        // undecidable: that build satisfies it, its siblings do not.
        assert_eq!(
            TclVersion::V8_6.satisfies_any_ternary(&[exact_requirement("8.6.14")]),
            Ternary::Inert,
        );
    }

    /// TN — a malformed requirement is refused rather than abstained on, the
    /// same conservative reading [`super::version_satisfies`] takes.
    #[test]
    fn a_malformed_requirement_is_not_satisfied() {
        for requirement in ["", "x", "1-2-3", " 8.6", "8.6.", "8.6c1"] {
            assert_eq!(
                TclVersion::V8_6.satisfies_any_ternary(&[requirement]),
                Ternary::No,
                "{requirement}"
            );
        }
    }

    /// TN — every two-component requirement form still decides, and the OR
    /// short-circuits on a satisfied one beside an undecidable one.
    #[test]
    fn two_component_requirements_still_decide() {
        for requirement in ["8.5", "8.5-", "8.5-9.0", "9-", "9"] {
            assert_ne!(
                TclVersion::V9_0.satisfies_any_ternary(&[requirement]),
                Ternary::Inert,
                "{requirement}"
            );
        }
        assert_eq!(
            TclVersion::V9_0.satisfies_any_ternary(&["9.0.1", "9"]),
            Ternary::Yes,
        );
        // Both requirements name the 9 line, which no 8.6.x reaches — so the
        // OR is a decided `No`, not an abstention.
        assert_eq!(
            TclVersion::V8_6.satisfies_any_ternary(&["9.0.1", "9"]),
            Ternary::No,
        );
        assert_eq!(TclVersion::V8_6.satisfies_any_ternary(&["9"]), Ternary::No);
        // …and an undecidable requirement beside a refused one still carries
        // the whole test to `Inert`.
        assert_eq!(
            TclVersion::V8_6.satisfies_any_ternary(&["8.6.14-", "9"]),
            Ternary::Inert,
        );
    }

    /// Per-rule TP/FP/TN/FN for the four requirement forms.
    ///
    /// The whole grid lives in the pinned corpus
    /// (`tests/data/package_version_oracle.txt`); these are the rows that name
    /// the rule they exercise, so a regression reads as "the min-bound rule
    /// broke" rather than "142 corpus pairs disagree".
    #[test]
    fn each_requirement_form_decides_its_own_way() {
        use super::version_satisfies as sat;
        // Min bound within the major: `[1.2, 2)`.
        assert!(sat("1.2", "1.2"), "TP — the bound itself");
        assert!(sat("1.10", "1.2"), "TP — 10 is a number, not a string tail");
        assert!(sat("1.2.3", "1.2"), "TP — a patch release of the bound");
        assert!(!sat("1.1", "1.2"), "TN — below the bound");
        assert!(!sat("2.0", "1.2"), "FP guard — the next major is excluded");
        assert!(!sat("0.9", "1.2"), "TN — a lower major");
        // …and the alpha of the bound *is* accepted (the `a0` pad), which is
        // the rule a naive `>=` comparison gets wrong in the FN direction.
        assert!(sat("1.2a1", "1.2"), "TP — `vsatisfies 1.2a1 1.2` is 1");
        assert!(!sat("1.2a1", "1.2.0"), "TN — but not of a longer bound");

        // Open-ended `min-`: no upper bound at all, so the next major counts.
        assert!(sat("2.0", "1.2-"), "TP — no major cap");
        assert!(sat("1.2a1", "1.2-"), "TP — the alpha pad applies here too");
        assert!(!sat("1.1", "1.2-"), "TN — still bounded below");

        // Half-open range `min-max`.
        assert!(sat("1.9", "1.2-2.0"), "TP — inside");
        assert!(!sat("2.0", "1.2-2.0"), "FP guard — the max is excluded");
        assert!(!sat("1.1", "1.2-2.0"), "TN — below the min");
        assert!(!sat("1.3", "1.2a1-1.3"), "FP guard — max excluded, padded");

        // Degenerate `v-v` — what `-exact` builds.
        assert!(sat("2.0", "2.0-2.0"), "TP");
        assert!(
            sat("2.0.0", "2.0-2.0"),
            "TP — trailing zeros are not a digit"
        );
        assert!(!sat("2.0a1", "2.0-2.0"), "FP guard — no alpha pad on exact");
        assert!(!sat("2.3", "2.0-2.0"), "TN — a later release");

        // Malformed: real Tcl raises, so nothing satisfies.
        for bad in ["1.2-1.3-1.4", "-1.2", "", "a-b", "1.2-x"] {
            assert!(!sat("1.2", bad), "malformed requirement {bad:?}");
        }
        for bad in ["", "1.", ".1", "1..2", "1a", "1a1b2", " 1.2"] {
            assert!(!sat(bad, "1.2"), "malformed version {bad:?}");
        }
    }

    /// `select_package_version`'s two selection axes: highest
    /// acceptable version, and `package prefer`'s stable-first tie-break.
    #[test]
    fn selection_takes_the_highest_acceptable_preferring_stable() {
        use super::{PackagePrefer, select_package_version as pick};
        let avail = ["1.5", "2.3", "2.0"];
        // TP — unconstrained picks the best, not index 0.
        assert_eq!(pick(&avail, &[], PackagePrefer::Stable), Some(1));
        // TP — a constraint narrows, then the best of what is left wins.
        assert_eq!(pick(&avail, &["2.0"], PackagePrefer::Stable), Some(1));
        assert_eq!(pick(&avail, &["1.2"], PackagePrefer::Stable), Some(0));
        // TP — the requirement list is an OR.
        assert_eq!(
            pick(&avail, &["1.2", "2.0"], PackagePrefer::Stable),
            Some(1)
        );
        // TN — nothing acceptable, and an empty candidate list.
        assert_eq!(pick(&avail, &["3.0"], PackagePrefer::Stable), None);
        assert_eq!(pick::<&str>(&[], &[], PackagePrefer::Stable), None);
        // TN — a candidate whose version does not parse is skipped, not
        // treated as version 0.
        assert_eq!(
            pick(&["not-a-version", "1.0"], &[], PackagePrefer::Stable),
            Some(1)
        );

        // Prefer: the prerelease is the higher version but loses by default.
        let mixed = ["1.2", "1.3b1"];
        assert_eq!(pick(&mixed, &[], PackagePrefer::Stable), Some(0));
        assert_eq!(pick(&mixed, &[], PackagePrefer::Latest), Some(1));
        // FN guard — with nothing stable to prefer, the prerelease still wins
        // under `stable`; abstaining there would resolve nothing at all.
        assert_eq!(pick(&["1.3b1"], &[], PackagePrefer::Stable), Some(0));
        // Ties keep the earlier candidate, so discovery order breaks them.
        assert_eq!(pick(&["1.0", "1.0.0"], &[], PackagePrefer::Stable), Some(0));
    }

    #[test]
    fn version_string_round_trips_through_from_package_version() {
        for v in TclVersion::ALL {
            assert_eq!(
                TclVersion::from_package_version(v.version_string()),
                Some(v)
            );
        }
    }

    #[test]
    fn release_profile_names_cover_every_runtime_choice() {
        for (version, profile) in [
            (TclVersion::V8_4, "tcl8.4"),
            (TclVersion::V8_5, "tcl8.5"),
            (TclVersion::V8_6, "tcl8.6"),
            (TclVersion::V9_0, "tcl9.0"),
            (TclVersion::V9_1, "tcl9.1"),
        ] {
            assert_eq!(version.dialect_profile_name(), profile);
        }
    }

    #[test]
    fn string_character_model_changes_at_tcl_nine() {
        assert_eq!(
            TclVersion::V8_6.string_character_model(),
            StringCharacterModel::Utf16CodeUnits
        );
        assert_eq!(
            TclVersion::V9_0.string_character_model(),
            StringCharacterModel::UnicodeScalars
        );
    }

    /// Issue #2128: the counting model is three-valued, not two. Each row is
    /// a witness measured with
    /// `string length [encoding convertfrom utf-8 …]` on the real tclsh of
    /// that release, under `LANG=C.UTF-8`.
    ///
    /// The supplementary character is the discriminator; `é` and `€` are here
    /// to pin that 8.4/8.5 are *not* byte counting, which is the reading that
    /// would otherwise seem to fit the 4.
    #[test]
    fn string_character_model_is_three_valued_issue_2128() {
        let two_byte = "\u{00E9}"; // é
        let three_byte = "\u{20AC}"; // €
        let supplementary = "\u{1F600}"; // 😀

        for (version, expected_supplementary) in [
            (TclVersion::V8_4, 4),
            (TclVersion::V8_5, 4),
            (TclVersion::V8_6, 2),
            (TclVersion::V9_0, 1),
            (TclVersion::V9_1, 1),
        ] {
            let model = version.string_character_model();
            assert_eq!(
                model.count(supplementary),
                expected_supplementary,
                "{version:?} counts a supplementary character",
            );
            // Every release agrees on everything inside the BMP.
            assert_eq!(model.count(two_byte), 1, "{version:?} counts é");
            assert_eq!(model.count(three_byte), 1, "{version:?} counts €");
        }

        // 8.4/8.5 must be their own variant, not the 8.6 one.
        assert_eq!(
            TclVersion::V8_4.string_character_model(),
            StringCharacterModel::BmpCharsElseUtf8Bytes,
        );
        assert_ne!(
            TclVersion::V8_4.string_character_model(),
            TclVersion::V8_6.string_character_model(),
        );

        // Unanimity is over all three models. A BMP string is still folded
        // without a stated release; a supplementary one is not, where the old
        // 8.6/9.0-pair rule would have answered 2 and been wrong for 8.4.
        assert_eq!(StringCharacterModel::count_for(None, three_byte), Some(1));
        assert_eq!(StringCharacterModel::count_for(None, supplementary), None);
    }

    /// Issue #2170: the model's units, not just their count. Measured with
    /// `scan [string index $s $i] %c` over every index of a literal
    /// `a<U+1D11E>b` in a UTF-8 script, `LANG=C.UTF-8`:
    ///
    /// | release | code points |
    /// |---|---|
    /// | 8.4.20, 8.5.19 | 97 240 157 132 158 98 |
    /// | 8.6.18 | 97 55348 56606 98 |
    /// | 9.0.4, 9.1.0 | 97 119070 98 |
    ///
    /// 8.6's surrogate halves cannot be held apart, so the pair is one run of
    /// two units.
    #[test]
    fn units_are_the_releases_characters_issue_2170() {
        let runs = |version: TclVersion, value: &str| -> Vec<(u32, usize)> {
            version
                .string_character_model()
                .units(value)
                .map(|run| (u32::from(run.held), run.units))
                .collect()
        };
        let subject = "a\u{1D11E}b";
        for version in [TclVersion::V8_4, TclVersion::V8_5] {
            assert_eq!(
                runs(version, subject),
                [(97, 1), (240, 1), (157, 1), (132, 1), (158, 1), (98, 1)],
                "{version:?}"
            );
        }
        assert_eq!(
            runs(TclVersion::V8_6, subject),
            [(97, 1), (0x1D11E, 2), (98, 1)]
        );
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(
                runs(version, subject),
                [(97, 1), (0x1D11E, 1), (98, 1)],
                "{version:?}"
            );
        }
        // `count` is the units' sum under every model.
        for model in StringCharacterModel::ALL {
            for value in ["", "abc", "\u{00E9}\u{20AC}", subject, "\u{1F600}\u{1D11E}"] {
                assert_eq!(
                    model.count(value),
                    model.units(value).map(|run| run.units).sum::<usize>(),
                    "{model:?} {value:?}"
                );
            }
        }
    }

    #[test]
    fn package_error_codes_follow_the_measured_release_boundaries() {
        use super::PackageDiagnostic;
        for version in TclVersion::ALL {
            assert_eq!(
                version.package_error_code(PackageDiagnostic::BadResult),
                (version >= TclVersion::V8_6).then_some(&["TCL", "PACKAGE", "BADRESULT"][..]),
                "{version:?}"
            );
            assert_eq!(
                version.package_error_code(PackageDiagnostic::NotPresent),
                (version >= TclVersion::V8_5).then_some(&["TCL", "LOOKUP", "PACKAGE"][..]),
                "{version:?}"
            );
            assert_eq!(
                version.has_package_requirement_ranges(),
                version != TclVersion::V8_4,
                "{version:?}"
            );
        }
        assert_eq!(
            super::validate_requirement_for("1-2", TclVersion::V8_4),
            Err(super::RequirementValidationError::InvalidVersion("1-2"))
        );
        assert_eq!(
            super::validate_requirement_for("1-2", TclVersion::V8_5),
            Ok(())
        );
    }

    #[test]
    fn structured_error_stacks_begin_at_tcl_eight_six() {
        assert!(!TclVersion::V8_4.has_error_stack());
        assert!(!TclVersion::V8_5.has_error_stack());
        assert!(TclVersion::V8_6.has_error_stack());
        assert!(TclVersion::V9_0.has_error_stack());
        assert!(TclVersion::V9_1.has_error_stack());
    }

    /// The characters the real 8.6.18 and 8.6.19 class or convert
    /// differently, and two that match one of them without case.
    #[test]
    fn patch_releases_of_8_6_disagree_on_later_characters_only() {
        for c in "\u{0558}\u{058B}\u{058C}\u{05C8}\u{05C9}\u{0B53}\u{0B54}\u{1ADE}\u{1ADF}\
                  \u{1AEC}\u{1AED}\u{1AEE}\u{1AEF}\u{1AF0}\u{208F}\u{209D}\u{209E}\u{209F}\
                  \u{20C2}\u{20C3}\u{20C4}\u{2E60}\u{2E61}\u{2E62}\u{2E63}\u{A7DD}\u{A7E2}\
                  \u{AB4B}\u{AB4C}\u{AB6C}\u{AB6D}\u{0277}\u{027C}"
            .chars()
        {
            assert!(!TclVersion::V8_6.patch_releases_agree_on(c), "{c:?}");
            assert!(TclVersion::V9_0.patch_releases_agree_on(c), "{c:?}");
        }
        // Unicode 7 and 9 added these after 8.6.0.
        for c in "\u{A7AD}\u{1C80}".chars() {
            assert!(!TclVersion::V8_6.patch_releases_agree_on(c), "{c:?}");
        }
        for c in "aZ_ \u{00E9}\u{0416}\u{03C9}\u{4E2D}\u{20AC}".chars() {
            assert!(TclVersion::V8_6.patch_releases_agree_on(c), "{c:?}");
        }
    }
}
