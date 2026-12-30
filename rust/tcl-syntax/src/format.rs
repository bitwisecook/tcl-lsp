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

//! Tcl `format` conversion-specifier grammar — the shared spec parser.
//!
//! Parses one `%…` conversion (`%[flags][width][.precision]verb`) into a
//! [`Spec`], the structured form both consumers render from: the LSP/compiler's
//! version-aware const-folder (`tcl-registry`) and the WASM runtime's renderer
//! over its own value type. Rendering is **not** here — it is value-type- and
//! dialect-specific, so each consumer owns it; this module is the one place the
//! specifier *grammar* lives (reference Tcl 9.0 `Tcl_AppendFormatToObj`,
//! `tmp/tcl9.0.4/generic/tclStringObj.c`).
//!
//! Arg-driven `*` width/`.*` precision parse into `width_star`/`precision_star`
//! (the runtime renderer consumes a leading argument; the const-folder declines
//! them), and a positional `%n$` selector into `arg_index`. The modelled subset
//! still bails (`None`) on an over-[`MAX_FIELD`] field and on unknown size
//! modifiers — a missed parse is never wrong for a const-fold, and the runtime
//! can extend it.

/// Field sizes beyond this bail — never fold a literal into kilobytes of
/// padding (sound: a missed fold is never wrong).
pub const MAX_FIELD: usize = 1000;

bitflags::bitflags! {
    /// The printf conversion flags parsed from a `%…` spec.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct FmtFlags: u8 {
        /// `-` left-justify.
        const MINUS = 1 << 0;
        /// `+` always show a sign.
        const PLUS = 1 << 1;
        /// ` ` space before a non-negative number.
        const SPACE = 1 << 2;
        /// `0` zero-pad.
        const ZERO = 1 << 3;
        /// `#` alternate form.
        const HASH = 1 << 4;
    }
}

/// A C size modifier on a `format` conversion.
///
/// The spelling is preserved even where Tcl gives multiple modifiers the same
/// effective width. Consumers that do not model the modifier's coercion must
/// therefore decline the conversion rather than accidentally treating it as
/// an unmodified one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeModifier {
    /// `h` — truncate an integer conversion to C `short` width.
    Short,
    /// `I` — use Tcl 9's C `int` width.
    Int,
    /// `I32` — use Tcl 9's C `int` width explicitly.
    Int32,
    /// `I64` — use Tcl 9's wide-integer width explicitly.
    Int64,
    /// `l` — use Tcl's wide-integer path.
    Long,
    /// `ll` — use Tcl's bignum path.
    LongLong,
    /// `j` — use Tcl's wide-integer path.
    IntMax,
    /// `z` — use pointer-sized integer width.
    Size,
    /// `q` — use Tcl's wide-integer path.
    Quad,
    /// `t` — use pointer-sized integer width.
    PtrDiff,
    /// `L` — use Tcl's bignum path.
    Big,
}

/// The integer width an integer conversion renders through, once the size
/// modifier and the release are both known.
///
/// C Tcl's rule is one rule: take the value modulo 2^width, then read those
/// bits **signed** for `d`/`i` and **unsigned** for `u`/`x`/`X`/`o`/`b`.
/// Measured on tclsh 8.4.20/8.5.19/8.6.18/9.0.4/9.1b0 —
/// `format %hd 5000000000` is `-3584` and `format %hu 5000000000` is `61952`
/// on every one of them, `format %hd 32768` is `-32768`, and
/// `format %d 4294967296` is `4294967296` on 8.x but `0` on 9.x.
///
/// Two of C Tcl's widths are properties of the build's C ABI, not of the
/// release: C `long` (the unmodified width before Tcl 9) and the pointer test
/// `sizeof(void *) > sizeof(int)` (Tcl 9's `z`, `t` and `%p`). This crate
/// answers both for **LP64** — [`Self::C_LONG`] and [`Self::POINTER`] — on
/// every target it is compiled for, wasm32 included, rather than carrying a
/// platform axis in `tcl-dialect`. LP64 is what every reference tclsh measured
/// here runs on. LLP64 (64-bit Windows: 32-bit `long`) and ILP32 (32-bit
/// hosts: 32-bit `long` and pointers) are **known-unverified**: C Tcl's source
/// says they differ, but no oracle on either ABI has been run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerWidth {
    /// C `short`, from an `h` modifier. 16 bits on every platform Tcl
    /// supports, so this one needs no platform axis.
    Short,
    /// C `int` — Tcl 9's width for an unmodified integer conversion. 32 bits
    /// on every platform Tcl supports.
    Int,
    /// 64 bits: `Tcl_WideInt`, and C `long` and pointers on LP64.
    Wide,
}

impl IntegerWidth {
    /// C `long` on LP64, the unmodified integer width before Tcl 9 (C Tcl
    /// 8.x reads the value with `Tcl_GetLongFromObj`). 32 bits on LLP64 and
    /// ILP32, which are not modelled.
    pub const C_LONG: Self = Self::Wide;

    /// Tcl 9's `z`, `t` and `%p` width, chosen by `sizeof(void *) >
    /// sizeof(int)`: wide on LP64 (and LLP64), C `int` on ILP32, which is not
    /// modelled — so this is wide on a wasm32 build too.
    pub const POINTER: Self = Self::Wide;

    /// The mask selecting this width's low bits, or `None` for the full
    /// 64, whose mask does not fit a positive `i64`.
    const fn low_mask(self) -> Option<i64> {
        match self {
            Self::Short => Some(0xFFFF),
            Self::Int => Some(0xFFFF_FFFF),
            Self::Wide => None,
        }
    }

    /// The value's low bits, read as a signed integer of this width.
    ///
    /// Masked and sign-extended arithmetically rather than cast: a narrowing
    /// cast is what `clippy::pedantic` rejects, and the arithmetic says what
    /// is meant.
    #[must_use]
    pub fn signed(self, value: i64) -> i64 {
        let Some(mask) = self.low_mask() else {
            return value;
        };
        let sign_bit = (mask >> 1) + 1;
        let low = value & mask;
        if low & sign_bit == 0 {
            low
        } else {
            low - mask - 1
        }
    }

    /// The value's low bits, read as an unsigned integer of this width.
    #[must_use]
    pub fn unsigned(self, value: i64) -> u64 {
        // The two's-complement bit pattern, without a sign-losing cast.
        let bits = u64::from_ne_bytes(value.to_ne_bytes());
        match self.low_mask() {
            Some(mask) => bits & u64::from_ne_bytes(mask.to_ne_bytes()),
            None => bits,
        }
    }
}

/// The width `size` selects for an integer conversion under `syntax`.
///
/// The one owner of this policy, so the renderers cannot drift apart on it.
///
/// The ABI-dependent answers are LP64's (see [`IntegerWidth`]): an unmodified
/// conversion before Tcl 9 is [`IntegerWidth::C_LONG`], and `z`/`t` are
/// [`IntegerWidth::POINTER`]. Explicit `l`, `j`, `q` and `I64` are
/// `Tcl_WideInt` on every ABI.
///
/// `ll` and `L` select Tcl's **bignum** path, not a 64-bit one —
/// `format %lld 9223372036854775808` prints `9223372036854775808` where `%ld`
/// prints `-9223372036854775808`. They answer `Wide` here because a renderer
/// whose value type is `i64` has already lost the distinction; the shared
/// renderer takes the bignum path before it asks.
#[must_use]
pub fn integer_width(
    size: Option<SizeModifier>,
    syntax: tcl_dialect::NumberSyntax,
) -> IntegerWidth {
    match size {
        Some(SizeModifier::Short) => IntegerWidth::Short,
        Some(SizeModifier::Int | SizeModifier::Int32) => IntegerWidth::Int,
        Some(SizeModifier::Size | SizeModifier::PtrDiff) => IntegerWidth::POINTER,
        Some(
            SizeModifier::Int64
            | SizeModifier::Long
            | SizeModifier::LongLong
            | SizeModifier::IntMax
            | SizeModifier::Quad
            | SizeModifier::Big,
        ) => IntegerWidth::Wide,
        // Unmodified: Tcl 9 renders through C `int`, 8.x through C `long`.
        // `NumberSyntax::Tcl90` is this module's existing discriminator for
        // "Tcl 9 or later" (it already decides the `%#d` -> `0d` prefix). Jim
        // formats every non-`h` integer as `jim_wide` whatever the ABI
        // (jimsh 0.84: `format %d 4294967296` is `4294967296`).
        None => match syntax {
            tcl_dialect::NumberSyntax::Tcl90 => IntegerWidth::Int,
            tcl_dialect::NumberSyntax::Jim | tcl_dialect::NumberSyntax::Jim080 => {
                IntegerWidth::Wide
            }
            tcl_dialect::NumberSyntax::Tcl84 | tcl_dialect::NumberSyntax::Tcl85 => {
                IntegerWidth::C_LONG
            }
        },
    }
}

/// The bits Tcl 9's `%p` renders for `value` under `size`, on LP64.
///
/// `%p` forces C Tcl's wide read whenever [`IntegerWidth::POINTER`] is wide,
/// whatever the modifier, so `format %Ip 4294967296` is `0x100000000`. An `h`
/// modifier still selects the `short` rendering branch, whose zero-initialised
/// `short` the wide read never assigns: `format %hp 65537` is `0x0` on tclsh
/// 9.0.4 and 9.1.0.
/// `%llp` and `%Lp` render an uninitialised wide there (a different value per
/// run), which no model can reproduce; they answer the wide bits.
#[must_use]
pub fn pointer_bits(size: Option<SizeModifier>, value: i64) -> u64 {
    match size {
        Some(SizeModifier::Short) => 0,
        _ => IntegerWidth::POINTER.unsigned(value),
    }
}

impl SizeModifier {
    /// Whether this modifier selects Tcl's bignum formatting path.
    #[must_use]
    pub fn is_big(self) -> bool {
        matches!(self, Self::LongLong | Self::Big)
    }

    /// Whether a `format` whose numerals follow `syntax` accepts this
    /// modifier. Jim accepts `h`, `l` and `ll` (jimsh 0.84).
    #[must_use]
    pub fn accepted_under(self, syntax: tcl_dialect::NumberSyntax) -> bool {
        match self.minimum_version() {
            None => true,
            Some(tcl_dialect::TclVersion::V8_5) => syntax != tcl_dialect::NumberSyntax::Tcl84,
            Some(_) => syntax == tcl_dialect::NumberSyntax::Tcl90,
        }
    }

    /// The byte a release that predates this modifier reads as the verb, and
    /// so names in `bad field specifier "…"`: `format %zd 1` and
    /// `format %z 1` are both `bad field specifier "z"` before Tcl 9, and
    /// `format %lld 1` is `bad field specifier "l"` on Tcl 8.4.
    #[must_use]
    pub const fn lead_byte(self) -> u8 {
        match self {
            Self::Short => b'h',
            Self::Int | Self::Int32 | Self::Int64 => b'I',
            Self::Long | Self::LongLong => b'l',
            Self::IntMax => b'j',
            Self::Size => b'z',
            Self::Quad => b'q',
            Self::PtrDiff => b't',
            Self::Big => b'L',
        }
    }

    /// Tcl release surface that first accepts this spelling.
    ///
    /// Tcl 8.4 accepts `h` and a single `l`. Tcl 8.5 adds `ll`; Tcl 9.0
    /// adds the C99/POSIX spellings `j`, `z`, `q`, `t`, and `L`.
    const fn surface(self) -> &'static [SpecSurface] {
        match self {
            Self::Short | Self::Long => &[],
            Self::Int | Self::Int32 | Self::Int64 => SpecSurface::TCL90_PLUS,
            Self::LongLong => SpecSurface::TCL85_PLUS,
            Self::IntMax | Self::Size | Self::Quad | Self::PtrDiff | Self::Big => {
                SpecSurface::TCL90_PLUS
            }
        }
    }

    /// Lowest Tcl release that accepts this spelling, when gated.
    const fn minimum_version(self) -> Option<tcl_dialect::TclVersion> {
        match self {
            Self::Short | Self::Long => None,
            Self::Int | Self::Int32 | Self::Int64 => Some(tcl_dialect::TclVersion::V9_0),
            Self::LongLong => Some(tcl_dialect::TclVersion::V8_5),
            Self::IntMax | Self::Size | Self::Quad | Self::PtrDiff | Self::Big => {
                Some(tcl_dialect::TclVersion::V9_0)
            }
        }
    }

    /// Stable diagnostic spelling for this modifier lifecycle.
    const fn feature(self) -> &'static str {
        match self {
            Self::Short => "%h size modifier",
            Self::Int => "%I size modifier",
            Self::Int32 => "%I32 size modifier",
            Self::Int64 => "%I64 size modifier",
            Self::Long => "%l size modifier",
            Self::LongLong => "%ll size modifier",
            Self::IntMax => "%j size modifier",
            Self::Size => "%z size modifier",
            Self::Quad => "%q size modifier",
            Self::PtrDiff => "%t size modifier",
            Self::Big => "%L size modifier",
        }
    }
}

/// A single parsed `%…` conversion (the modelled subset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    /// The parsed flag set.
    pub flags: FmtFlags,
    /// Field width, if present.
    pub width: Option<usize>,
    /// `.precision`, if present (a bare `.` means `0`).
    pub precision: Option<usize>,
    /// The conversion verb byte (`d`/`s`/`x`/…).
    pub verb: u8,
    /// The width is `*` — taken from an argument at render time (consumed before
    /// the value). A negative argument left-justifies (sets `MINUS`).
    pub width_star: bool,
    /// The precision is `.*` — taken from an argument at render time.
    pub precision_star: bool,
    /// A 1-based positional argument selector (`%n$…`), if present: the
    /// conversion draws its value from `args[n-1]` instead of the next
    /// sequential argument (`format {%2$d-%1$d} 10 20` → `20-10`). `None` for
    /// the ordinary sequential form.
    ///
    /// **`Some(0)` is reachable**, and deliberately so: `%0$d` is grammatical
    /// — C Tcl parses the selector and then rejects the *index*, with
    /// `"%n$" argument index out of range` (tclsh8.6.18 / tclsh9.0.4,
    /// `format {%0$d} a b`). Refusing it here would instead re-read `0` as a
    /// zero-pad flag and leave `$` as the verb, reporting `bad field
    /// specifier` — a different error for the same input. So the 1-based →
    /// 0-based conversion is the consumer's, and a consumer that subtracts
    /// must do so checked; `tcl_cmd_core::format` raises C Tcl's own message
    /// on the underflow.
    pub arg_index: Option<usize>,
    /// The C size modifier, if present. A `ll` / `L` modifier selects Tcl's
    /// bignum path; in particular, its combination with `u` raises before Tcl
    /// 9.0 (oracle-verified: tclsh8.6 `format %llu 5` → "unsigned bignum
    /// format is invalid"; tclsh9.0.4 → `5`).
    pub size: Option<SizeModifier>,
}

/// Conversion verbs implemented by the shared `format` renderer.
#[must_use]
pub fn is_verb(verb: u8) -> bool {
    matches!(
        verb,
        b'a' | b'A'
            | b'b'
            | b'c'
            | b'd'
            | b'e'
            | b'E'
            | b'f'
            | b'g'
            | b'G'
            | b'i'
            | b'o'
            | b'p'
            | b's'
            | b'u'
            | b'x'
            | b'X'
            | b'%'
    )
}

use tcl_dialect::TclVersion;
use tcl_dialect::model::{SpecSurface, surface_admits};

/// The release a conversion verb arrived in; `None` for one every release has.
#[must_use]
pub const fn verb_since(verb: u8) -> Option<TclVersion> {
    match verb {
        b'b' => Some(TclVersion::V8_6),
        // `%p` was added with Tcl 9's extended format conversions; Tcl 8.4
        // rejects it as a bad field specifier.
        b'a' | b'A' | b'p' => Some(TclVersion::V9_0),
        _ => None,
    }
}

/// Whether a parsed conversion is available under the resolved dialect
/// profile.  Unknown-release profiles abstain rather than guessing.
#[must_use]
pub fn is_available(spec: &Spec, profile: &tcl_dialect::DialectProfile) -> bool {
    let admits = |required: &'static [SpecSurface]| {
        required.is_empty()
            || (profile.runtime_base.is_some()
                && surface_admits(required, Some(&profile.surface_query())))
    };
    let verb_surface = match verb_since(spec.verb) {
        Some(TclVersion::V8_6) => SpecSurface::TCL86_PLUS,
        Some(_) => SpecSurface::TCL90_PLUS,
        None => &[],
    };
    let size_surface = spec.size.map_or(&[][..], SizeModifier::surface);
    let unsigned_big_surface = if spec.size.is_some_and(SizeModifier::is_big) && spec.verb == b'u' {
        SpecSurface::TCL90_PLUS
    } else {
        &[]
    };
    // Release-invariant verbs remain recognisable for the permissive
    // profile; a version-gated verb must abstain until a release is resolved.
    admits(verb_surface) && admits(size_surface) && admits(unsigned_big_surface)
}

/// The outcome of parsing a width / `.precision` field.
enum Field {
    /// No digits were present.
    Absent,
    /// A parsed field size.
    Size(usize),
}

/// The parsed portion of a conversion whose verb has not arrived yet.
/// Runtime format rendering uses this to apply Tcl's ordinary argument
/// consumption and error precedence before reporting the incomplete field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartialSpec {
    /// Parsed flags.
    pub flags: FmtFlags,
    /// Parsed literal width, if any.
    pub width: Option<usize>,
    /// Parsed literal precision, if any.
    pub precision: Option<usize>,
    /// Width is supplied by an argument.
    pub width_star: bool,
    /// Precision is supplied by an argument.
    pub precision_star: bool,
    /// Positional argument selector, if present.
    pub arg_index: Option<usize>,
    /// Parsed size modifier, if present.
    pub size: Option<SizeModifier>,
}

/// A parser condition that a runtime renderer may need to distinguish from a
/// generic malformed conversion. The size modifier is retained because Tcl 9
/// reports a truncated `%I` family conversion as incomplete while Tcl 8
/// reports the modifier itself as unsupported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseSpecError {
    /// The fields ended before a conversion verb was present.
    MissingVerb(PartialSpec),
}

/// Parse one conversion's selector / flags / width / `.precision` / size / verb,
/// starting just past the `%` and advancing `i` past the verb. Bails on an
/// over-[`MAX_FIELD`] field or a missing verb.
pub fn parse_spec(fmt: &[u8], i: &mut usize) -> Option<Spec> {
    parse_spec_with_limit(fmt, i, MAX_FIELD)
}

/// Parse a conversion with an explicit field-size ceiling. Renderers use the
/// Tcl value limit; conservative constant-folders retain `MAX_FIELD`.
pub fn parse_spec_with_limit(fmt: &[u8], i: &mut usize, max_field: usize) -> Option<Spec> {
    parse_spec_with_limit_diagnostic(fmt, i, max_field)
        .ok()
        .flatten()
}

/// Parse a conversion while retaining the source-aware reason for a missing
/// verb. Most consumers should use [`parse_spec_with_limit`], which preserves
/// its historical `Option` API; runtime format rendering uses this form to
/// distinguish an incomplete Tcl 9 `%I` family conversion from Tcl 8's
/// unsupported `I` modifier.
pub fn parse_spec_with_limit_diagnostic(
    fmt: &[u8],
    i: &mut usize,
    max_field: usize,
) -> Result<Option<Spec>, ParseSpecError> {
    let partial = parse_partial_spec(fmt, i);
    let Some(&verb) = fmt.get(*i) else {
        return Err(ParseSpecError::MissingVerb(partial));
    };
    *i += 1;
    let spec = Spec {
        flags: partial.flags,
        width: partial.width,
        precision: partial.precision,
        verb,
        width_star: partial.width_star,
        precision_star: partial.precision_star,
        arg_index: partial.arg_index,
        size: partial.size,
    };
    if spec.width.is_some_and(|n| n > max_field) || spec.precision.is_some_and(|n| n > max_field) {
        Ok(None)
    } else {
        Ok(Some(spec))
    }
}

fn parse_partial_spec(fmt: &[u8], i: &mut usize) -> PartialSpec {
    // Optional positional selector `n$` (1-based), right after the `%` and
    // before any flags. A digit run not followed by `$` remains a width.
    let arg_index = parse_arg_index(fmt, i);
    let flags = parse_flags(fmt, i);
    let (width_star, width) = parse_width(fmt, i);
    let (precision_star, precision) = parse_precision(fmt, i);
    let size = parse_size_modifier(fmt, i);
    PartialSpec {
        flags,
        width,
        precision,
        width_star,
        precision_star,
        arg_index,
        size,
    }
}

fn parse_flags(fmt: &[u8], i: &mut usize) -> FmtFlags {
    let mut flags = FmtFlags::empty();
    loop {
        let bit = match fmt.get(*i) {
            Some(b'-') => FmtFlags::MINUS,
            Some(b'+') => FmtFlags::PLUS,
            Some(b' ') => FmtFlags::SPACE,
            Some(b'0') => FmtFlags::ZERO,
            Some(b'#') => FmtFlags::HASH,
            _ => break,
        };
        flags |= bit;
        *i += 1;
    }
    flags
}

fn parse_width(fmt: &[u8], i: &mut usize) -> (bool, Option<usize>) {
    let width_star = fmt.get(*i) == Some(&b'*');
    let width = if width_star {
        *i += 1;
        None
    } else {
        match parse_field(fmt, i) {
            Field::Absent => None,
            Field::Size(n) => Some(n),
        }
    };
    (width_star, width)
}

fn parse_precision(fmt: &[u8], i: &mut usize) -> (bool, Option<usize>) {
    if fmt.get(*i) != Some(&b'.') {
        return (false, None);
    }
    *i += 1;
    if fmt.get(*i) == Some(&b'*') {
        *i += 1;
        return (true, None);
    }
    // A `.` with no digits means precision 0.
    let precision = Some(match parse_field(fmt, i) {
        Field::Absent => 0,
        Field::Size(n) => n,
    });
    (false, precision)
}

/// Parse C size modifiers, retaining Tcl 9's explicit `I32` and `I64` forms.
/// `hh` is intentionally not accepted; its second `h` remains the verb.
fn parse_size_modifier(fmt: &[u8], i: &mut usize) -> Option<SizeModifier> {
    match fmt.get(*i) {
        Some(b'l') => {
            *i += 1;
            if fmt.get(*i) == Some(&b'l') {
                *i += 1;
                Some(SizeModifier::LongLong)
            } else {
                Some(SizeModifier::Long)
            }
        }
        Some(b'L') => {
            *i += 1;
            Some(SizeModifier::Big)
        }
        Some(b'h') => {
            *i += 1;
            Some(SizeModifier::Short)
        }
        Some(b'I') => {
            if fmt.get(*i + 1) == Some(&b'6') && fmt.get(*i + 2) == Some(&b'4') {
                *i += 3;
                Some(SizeModifier::Int64)
            } else if fmt.get(*i + 1) == Some(&b'3') && fmt.get(*i + 2) == Some(&b'2') {
                *i += 3;
                Some(SizeModifier::Int32)
            } else {
                *i += 1;
                Some(SizeModifier::Int)
            }
        }
        Some(b'j') => {
            *i += 1;
            Some(SizeModifier::IntMax)
        }
        Some(b'z') => {
            *i += 1;
            Some(SizeModifier::Size)
        }
        Some(b'q') => {
            *i += 1;
            Some(SizeModifier::Quad)
        }
        Some(b't') => {
            *i += 1;
            Some(SizeModifier::PtrDiff)
        }
        _ => None,
    }
}

/// Parse an optional positional selector `n$` (1-based) at `*i`. Advances `i`
/// past `n$` and returns `Some(n)` only when a digit run is immediately
/// followed by `$`; otherwise leaves `i` unchanged (the digits are a width).
///
/// The digit run has no lower bound, so `%0$d` yields `Some(0)` — see
/// [`FormatSpec::arg_index`] for why that is the grammar C Tcl implements and
/// what the consumer owes.
fn parse_arg_index(fmt: &[u8], i: &mut usize) -> Option<usize> {
    let mut j = *i;
    let mut n = 0usize;
    while let Some(&d) = fmt.get(j) {
        if !d.is_ascii_digit() {
            break;
        }
        n = n.checked_mul(10)?.checked_add(usize::from(d - b'0'))?;
        j += 1;
    }
    if j > *i && fmt.get(j) == Some(&b'$') {
        *i = j + 1;
        Some(n)
    } else {
        None
    }
}

/// Parse a run of decimal digits as a width / precision field, advancing `i`.
/// Saturates on overflow; the caller applies its own field-size ceiling.
fn parse_field(fmt: &[u8], i: &mut usize) -> Field {
    let start = *i;
    let mut n = 0usize;
    while let Some(&d) = fmt.get(*i) {
        if !d.is_ascii_digit() {
            break;
        }
        n = n.saturating_mul(10).saturating_add(usize::from(d - b'0'));
        *i += 1;
    }
    if *i == start {
        Field::Absent
    } else {
        Field::Size(n)
    }
}
/// One version-gated feature used in a format string — the §6
/// argument-DSL rung (dialect-profile-model.md): the conversion parses
/// everywhere, but *raises at runtime* below `min`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionGatedUse {
    /// Byte offset of the `%` that starts the conversion, within the
    /// format string.
    pub offset: usize,
    /// Human-readable feature name (`"%b binary conversion"`).
    pub feature: &'static str,
    /// The lowest Tcl release that accepts it.
    pub min: tcl_dialect::TclVersion,
}

/// Scan a `format` %-string for version-gated conversions, reporting every
/// use with its introducing release — the caller compares against the
/// dialect's effective Tcl version.
///
/// Modelled (evidence-bounded):
/// - `%b` (binary) — added in Tcl 8.6 (raises "bad field specifier" on
///   8.4/8.5).
/// - `%p` (pointer-style hexadecimal) — added in Tcl 9.0.
/// - `ll` — added in Tcl 8.5; `j`/`z`/`q`/`t`/`L` — Tcl 9.0+.
/// - the `ll`/`L` + `u` combination — unsigned bignum, Tcl 9.0+
///   (oracle-verified: tclsh8.6 `format %llu 5` → "unsigned bignum format
///   is invalid"; tclsh9.0.4 → `5`).
///
/// Unparseable conversions contribute nothing — a missed check is never
/// a false positive.
#[must_use]
pub fn version_gated_uses(fmt: &str) -> Vec<VersionGatedUse> {
    use tcl_dialect::TclVersion;
    let bytes = fmt.as_bytes();
    let mut uses = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        if bytes.get(i) == Some(&b'%') {
            i += 1;
            continue;
        }
        let Some(spec) = parse_spec(bytes, &mut i) else {
            // Unparseable — skip a byte and resynchronise on the next `%`.
            i = start + 1;
            continue;
        };
        if spec.verb == b'b' {
            uses.push(VersionGatedUse {
                offset: start,
                feature: "%b binary conversion",
                min: TclVersion::V8_6,
            });
        }
        if spec.verb == b'p' {
            uses.push(VersionGatedUse {
                offset: start,
                feature: "%p pointer conversion",
                min: TclVersion::V9_0,
            });
        }
        if let Some(size) = spec.size
            && let Some(min) = size.minimum_version()
        {
            uses.push(VersionGatedUse {
                offset: start,
                feature: size.feature(),
                min,
            });
        }
        if spec.size.is_some_and(SizeModifier::is_big) && spec.verb == b'u' {
            uses.push(VersionGatedUse {
                offset: start,
                feature: "%llu unsigned bignum conversion",
                min: TclVersion::V9_0,
            });
        }
    }
    uses
}

#[cfg(test)]
mod tests {
    use super::{IntegerWidth, integer_width};
    use tcl_dialect::NumberSyntax;

    /// #1782: the width table, and the two readings of the truncated bits.
    ///
    /// Values are transcripts from real tclsh (8.4.20 / 8.5.19 / 8.6.18 /
    /// 9.0.4 / 9.1b0), which agree on every `h` case and split only on the
    /// unmodified width.
    #[test]
    fn integer_width_follows_the_modifier_and_the_release_issue_1782() {
        // `h` is C `short` on every release — no platform axis needed.
        for syntax in [
            NumberSyntax::Tcl84,
            NumberSyntax::Tcl85,
            NumberSyntax::Tcl90,
            NumberSyntax::Jim,
        ] {
            assert_eq!(
                integer_width(Some(SizeModifier::Short), syntax),
                IntegerWidth::Short,
                "{syntax:?}"
            );
        }

        // Unmodified: `int` from Tcl 9, C `long` (LP64: 64 bits) before it.
        // jimsh 0.84 formats `%d 4294967296` as `4294967296` and `%u -1` as
        // `18446744073709551615`: Jim's `jim_wide`.
        assert_eq!(integer_width(None, NumberSyntax::Tcl84), IntegerWidth::Wide);
        assert_eq!(integer_width(None, NumberSyntax::Tcl85), IntegerWidth::Wide);
        assert_eq!(integer_width(None, NumberSyntax::Tcl90), IntegerWidth::Int);
        assert_eq!(integer_width(None, NumberSyntax::Jim), IntegerWidth::Wide);
        assert_eq!(
            integer_width(None, NumberSyntax::Jim080),
            IntegerWidth::Wide
        );

        // The Tcl 9 `I` family has fixed widths: `I`/`I32` are C `int`, while
        // `I64` is Tcl's wide-integer path. `z`/`t` are the pointer width,
        // wide on LP64 (tclsh 9.0.4: `format %zd 4294967296` is
        // `4294967296`, `format %tx -1` is `ffffffffffffffff`).
        for size in [SizeModifier::Int, SizeModifier::Int32] {
            assert_eq!(
                integer_width(Some(size), NumberSyntax::Tcl90),
                IntegerWidth::Int,
                "{size:?}"
            );
        }
        assert_eq!(
            integer_width(Some(SizeModifier::Int64), NumberSyntax::Tcl90),
            IntegerWidth::Wide
        );
        for size in [
            SizeModifier::Long,
            SizeModifier::LongLong,
            SizeModifier::IntMax,
            SizeModifier::Size,
            SizeModifier::Quad,
            SizeModifier::PtrDiff,
            SizeModifier::Big,
        ] {
            assert_eq!(
                integer_width(Some(size), NumberSyntax::Tcl90),
                IntegerWidth::Wide,
                "{size:?}"
            );
        }
    }

    /// The same low bits, read two ways — this is what `%hd` and `%hu`
    /// disagreeing about 5000000000 (`-3584` against `61952`) measures.
    #[test]
    fn a_widths_bits_read_signed_and_unsigned_issue_1782() {
        assert_eq!(IntegerWidth::Short.signed(5_000_000_000), -3584);
        assert_eq!(IntegerWidth::Short.unsigned(5_000_000_000), 61952);
        assert_eq!(IntegerWidth::Short.signed(32768), -32768);
        assert_eq!(IntegerWidth::Short.signed(-32769), 32767);

        assert_eq!(IntegerWidth::Int.signed(5_000_000_000), 705_032_704);
        assert_eq!(IntegerWidth::Int.signed(4_294_967_296), 0);
        assert_eq!(IntegerWidth::Int.unsigned(-1), 4_294_967_295);

        assert_eq!(IntegerWidth::Wide.signed(5_000_000_000), 5_000_000_000);
        assert_eq!(IntegerWidth::Wide.unsigned(-1), u64::MAX);
    }

    /// #2163: the ABI-dependent widths are LP64's on every compile target,
    /// so a wasm32 build answers what tclsh on an LP64 host answers.
    #[test]
    fn abi_dependent_widths_are_lp64_issue_2163() {
        assert_eq!(IntegerWidth::C_LONG, IntegerWidth::Wide);
        assert_eq!(IntegerWidth::POINTER, IntegerWidth::Wide);
        for size in [SizeModifier::Size, SizeModifier::PtrDiff] {
            assert_eq!(
                integer_width(Some(size), NumberSyntax::Tcl90),
                IntegerWidth::POINTER,
                "{size:?}"
            );
        }
        for syntax in [NumberSyntax::Tcl84, NumberSyntax::Tcl85] {
            assert_eq!(integer_width(None, syntax), IntegerWidth::C_LONG);
        }
    }

    /// tclsh 9.0.4 / 9.1.0 on LP64: `%p` keeps 64 bits under every modifier
    /// but `h`, which renders a short it never read.
    #[test]
    fn pointer_bits_follow_lp64_tcl9_issue_2163() {
        assert_eq!(pointer_bits(None, 4_294_967_296), 0x1_0000_0000);
        assert_eq!(
            pointer_bits(Some(SizeModifier::Int), 4_294_967_296),
            0x1_0000_0000
        );
        assert_eq!(pointer_bits(Some(SizeModifier::Int32), -1), u64::MAX);
        assert_eq!(pointer_bits(Some(SizeModifier::PtrDiff), -1), u64::MAX);
        assert_eq!(pointer_bits(Some(SizeModifier::Short), 65537), 0);
        assert_eq!(pointer_bits(Some(SizeModifier::Short), -1), 0);
    }

    /// The modifier gate and the byte each pre-9 release names, from tclsh
    /// 8.4.20 / 8.5.19 / 8.6.18 / 9.0.4 and jimsh 0.84.
    #[test]
    fn modifier_acceptance_follows_the_release_issue_2163() {
        let all = [
            SizeModifier::Short,
            SizeModifier::Int,
            SizeModifier::Int32,
            SizeModifier::Int64,
            SizeModifier::Long,
            SizeModifier::LongLong,
            SizeModifier::IntMax,
            SizeModifier::Size,
            SizeModifier::Quad,
            SizeModifier::PtrDiff,
            SizeModifier::Big,
        ];
        for size in all {
            assert!(size.accepted_under(NumberSyntax::Tcl90), "{size:?}");
        }
        for syntax in [
            NumberSyntax::Tcl84,
            NumberSyntax::Tcl85,
            NumberSyntax::Jim,
            NumberSyntax::Jim080,
        ] {
            for size in [SizeModifier::Short, SizeModifier::Long] {
                assert!(size.accepted_under(syntax), "{size:?} {syntax:?}");
            }
            for size in [
                SizeModifier::Int,
                SizeModifier::Int32,
                SizeModifier::Int64,
                SizeModifier::IntMax,
                SizeModifier::Size,
                SizeModifier::Quad,
                SizeModifier::PtrDiff,
                SizeModifier::Big,
            ] {
                assert!(!size.accepted_under(syntax), "{size:?} {syntax:?}");
            }
        }
        assert!(!SizeModifier::LongLong.accepted_under(NumberSyntax::Tcl84));
        assert!(SizeModifier::LongLong.accepted_under(NumberSyntax::Tcl85));
        assert!(SizeModifier::LongLong.accepted_under(NumberSyntax::Jim));

        let named: Vec<u8> = all.iter().map(|size| size.lead_byte()).collect();
        assert_eq!(named, b"hIIIlljzqtL");
    }

    use super::{
        ParseSpecError, SizeModifier, Spec, is_available, is_verb, parse_spec,
        parse_spec_with_limit, parse_spec_with_limit_diagnostic, pointer_bits, version_gated_uses,
    };
    use tcl_dialect::DialectProfile;

    #[test]
    fn verb_owner_matches_runtime_surface() {
        assert!(is_verb(b'b'));
        assert!(!is_verb(b'q'));
        assert!(is_verb(b'a'));
    }

    /// `%0$d` is grammatical: the selector parses, and it is the *index* C
    /// Tcl rejects one layer up. Rejecting it here would re-read `0` as a
    /// zero-pad flag and report `bad field specifier` for a different reason
    /// (#2076).
    #[test]
    fn a_zero_positional_selector_parses_and_is_the_consumers_to_reject() {
        let mut i = 0;
        let spec = parse_spec(b"0$d", &mut i).expect("a zero selector is still a complete spec");
        assert_eq!(spec.arg_index, Some(0));
        assert_eq!(spec.verb, b'd');
        assert_eq!(spec.width, None, "the digits are the selector, not a width");

        // The ordinary form is unchanged, and a digit run with no `$` is
        // still a width.
        let mut i = 0;
        assert_eq!(
            parse_spec(b"2$d", &mut i).expect("positional").arg_index,
            Some(2)
        );
        let mut i = 0;
        let width_only = parse_spec(b"2d", &mut i).expect("width");
        assert_eq!((width_only.arg_index, width_only.width), (None, Some(2)));
    }

    #[test]
    fn field_limits_distinguish_const_fold_and_runtime() {
        let mut i = 0;
        assert!(parse_spec(b"4294967294g", &mut i).is_none());
        let mut i = 0;
        let spec = parse_spec_with_limit(b"4294967294g", &mut i, usize::MAX)
            .expect("runtime accepts Tcl-sized width");
        assert_eq!(
            spec.width,
            Some("4294967294".parse::<usize>().unwrap_or(usize::MAX))
        );
        let mut i = 0;
        let spec = parse_spec_with_limit(b"18446744073709551614g", &mut i, usize::MAX)
            .expect("overflowing width remains a complete spec");
        assert_eq!(
            spec.width,
            Some(
                "18446744073709551614"
                    .parse::<usize>()
                    .unwrap_or(usize::MAX)
            )
        );
        let mut i = 0;
        assert_eq!(
            parse_spec_with_limit(
                b"#d",
                &mut i,
                usize::try_from(i32::MAX).expect("usize is at least 32 bits"),
            )
            .unwrap()
            .verb,
            b'd'
        );
    }

    #[test]
    fn size_modifier_spelling_is_preserved() {
        for (text, expected) in [
            (b"hd".as_slice(), SizeModifier::Short),
            (b"Id".as_slice(), SizeModifier::Int),
            (b"I32d".as_slice(), SizeModifier::Int32),
            (b"I64d".as_slice(), SizeModifier::Int64),
            (b"ld".as_slice(), SizeModifier::Long),
            (b"lld".as_slice(), SizeModifier::LongLong),
            (b"jd".as_slice(), SizeModifier::IntMax),
            (b"zd".as_slice(), SizeModifier::Size),
            (b"qd".as_slice(), SizeModifier::Quad),
            (b"td".as_slice(), SizeModifier::PtrDiff),
            (b"Ld".as_slice(), SizeModifier::Big),
        ] {
            let mut i = 0;
            let spec = parse_spec(text, &mut i).expect("size-modified spec parses");
            assert_eq!(
                spec.size,
                Some(expected),
                "{}",
                String::from_utf8_lossy(text)
            );
            assert_eq!(spec.verb, b'd');
            assert_eq!(i, text.len());
        }
        assert!(SizeModifier::LongLong.is_big());
        assert!(SizeModifier::Big.is_big());
        assert!(!SizeModifier::Short.is_big());
        assert!(!SizeModifier::Int.is_big());
        assert!(!SizeModifier::Int32.is_big());
        assert!(!SizeModifier::Int64.is_big());
    }

    #[test]
    fn malformed_i32_suffix_leaves_the_bad_verb_for_the_consumer() {
        let mut i = 0;
        let spec = parse_spec(b"I3d", &mut i).expect("I is a complete modifier");
        assert_eq!(spec.size, Some(SizeModifier::Int));
        assert_eq!(spec.verb, b'3');
        assert_eq!(i, 2);
    }

    #[test]
    fn truncated_i_family_retains_its_modifier_for_runtime_policy() {
        for (text, size) in [
            (b"I".as_slice(), SizeModifier::Int),
            (b"I32".as_slice(), SizeModifier::Int32),
            (b"I64".as_slice(), SizeModifier::Int64),
        ] {
            let mut i = 0;
            let Err(ParseSpecError::MissingVerb(partial)) =
                parse_spec_with_limit_diagnostic(text, &mut i, usize::MAX)
            else {
                panic!("{text:?} should retain its incomplete modifier");
            };
            assert_eq!(partial.size, Some(size), "{text:?}");
            assert!(!partial.width_star, "{text:?}");
            assert!(!partial.precision_star, "{text:?}");
            assert_eq!(partial.arg_index, None, "{text:?}");
            assert_eq!(i, text.len(), "{text:?}");
            let mut i = 0;
            assert!(parse_spec(text, &mut i).is_none(), "{text:?}");
        }
    }

    fn parsed(text: &[u8]) -> Spec {
        let mut i = 0;
        parse_spec(text, &mut i).expect("format spec parses")
    }

    #[test]
    fn size_modifier_availability_tracks_tcl_release() {
        let v84 = DialectProfile::find("tcl8.4").expect("Tcl 8.4 profile");
        let v85 = DialectProfile::find("tcl8.5").expect("Tcl 8.5 profile");
        let v86 = DialectProfile::find("tcl8.6").expect("Tcl 8.6 profile");
        let v90 = DialectProfile::find("tcl9.0").expect("Tcl 9.0 profile");

        for text in [b"hd".as_slice(), b"ld".as_slice()] {
            assert!(is_available(&parsed(text), v84));
        }
        assert!(!is_available(&parsed(b"lld"), v84));
        assert!(is_available(&parsed(b"lld"), v85));
        for text in [
            b"Id".as_slice(),
            b"I32d".as_slice(),
            b"I64d".as_slice(),
            b"jd".as_slice(),
            b"zd".as_slice(),
            b"qd".as_slice(),
            b"td".as_slice(),
            b"Ld".as_slice(),
        ] {
            assert!(!is_available(&parsed(text), v86), "{text:?}");
            assert!(is_available(&parsed(text), v90), "{text:?}");
        }
        assert!(!is_available(&parsed(b"llu"), v86));
        assert!(is_available(&parsed(b"llu"), v90));
        assert!(!is_available(&parsed(b"p"), v86));
        assert!(is_available(&parsed(b"p"), v90));
    }

    #[test]
    fn size_modifier_diagnostics_report_their_own_lifecycle() {
        let uses = version_gated_uses("%hd %ld %b %p %lld %Id %I32d %I64d %jd %zd %qd %td %Ld");
        assert_eq!(
            uses.iter()
                .map(|use_| (use_.feature, use_.min))
                .collect::<Vec<_>>(),
            vec![
                ("%b binary conversion", tcl_dialect::TclVersion::V8_6),
                ("%p pointer conversion", tcl_dialect::TclVersion::V9_0),
                ("%ll size modifier", tcl_dialect::TclVersion::V8_5),
                ("%I size modifier", tcl_dialect::TclVersion::V9_0),
                ("%I32 size modifier", tcl_dialect::TclVersion::V9_0),
                ("%I64 size modifier", tcl_dialect::TclVersion::V9_0),
                ("%j size modifier", tcl_dialect::TclVersion::V9_0),
                ("%z size modifier", tcl_dialect::TclVersion::V9_0),
                ("%q size modifier", tcl_dialect::TclVersion::V9_0),
                ("%t size modifier", tcl_dialect::TclVersion::V9_0),
                ("%L size modifier", tcl_dialect::TclVersion::V9_0),
            ]
        );
    }
}
