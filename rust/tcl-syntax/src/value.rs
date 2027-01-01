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

//! `ValueOps` — the value seam shared across Tcl runtimes.
//!
//! The evaluation parallel of [`crate::expr::ExprOps`], lifted from "evaluate an
//! `expr`" to "construct/inspect/shimmer a Tcl value". The pure command logic in
//! `tcl-cmd-core` (string/list/dict/…) is written **once**, generic over a
//! `ValueOps` implementor; each runtime plugs in its own value representation:
//!
//! - the **bytecode VM** over `Rc<Obj>` (cheap clone; copy-on-write list ops;
//!   `try_append_bytes_in_place` is always a no-op so the caller copies),
//! - the **WASM runtime** over `*mut TclObj` (24-byte C-ABI object; amortised
//!   in-place string growth via `try_append_bytes_in_place`).
//!
//! Two deliberate contract decisions:
//!
//! 1. **Tcl text.** The lossless methods return [`TclText`], so values can
//!    carry an isolated surrogate through Tcl 8.6 indexing, serialization,
//!    and concatenation. [`ValueOps::as_str`] remains the Unicode-scalar
//!    projection for Rust-oriented consumers. Byte-exact operations use
//!    [`ValueOps::as_bytes`] and [`ValueOps::new_bytes`].
//!
//! 2. **Copy-on-write is explicit, not implied.** The asymmetry between a runtime
//!    that can grow a buffer in place (when unshared) and one that always copies
//!    is encoded as the [`ValueOps::try_append_bytes_in_place`] /
//!    [`ValueOps::try_list_append_in_place`] capabilities (default: cannot),
//!    **not** as a hidden `strong_count` assumption.
//!
//! Coercion failures are a closed, runtime-agnostic set ([`ValueError`]) carrying
//! the canonical Tcl message, so a single shared body produces identical errors
//! across runtimes and `tcl-cmd-core` can lift them into its command error with
//! a plain `From`.

use std::rc::Rc;

use tcl_dialect::{StringCharacterModel, TclVersion};

use crate::number::Radix;
use crate::stored_text::StoredText;
use crate::text::TclText;

/// Count the release-defined Tcl characters in a UTF-8 string value.
///
/// Supplementary scalars span four units on Tcl 8.4 and 8.5, two UTF-16
/// units on Tcl 8.6, and one unit on Tcl 9. Runtime values can also use
/// [`TclText::char_len`] to count strings containing isolated surrogates.
#[must_use]
pub fn string_char_len(value: &str, version: TclVersion) -> usize {
    version.string_character_model().count(value)
}

/// C's `Tcl_GetIntFromObj` narrowing of a wide read: `INT_MIN` to `UINT_MAX`
/// is taken, an unsigned value truncated to its low 32 bits rather than
/// refused (`4294967295` reads -1), and anything wider is
/// [`ValueError::IntegerOverflow`].
///
/// # Errors
/// [`ValueError::IntegerOverflow`] outside `INT_MIN..=UINT_MAX`.
pub fn narrow_to_c_int(wide: i64) -> Result<i32, ValueError> {
    if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&wide) {
        return Err(ValueError::IntegerOverflow);
    }
    // C's `(int)` of the `long`: the low 32 bits.
    i32::try_from(wide)
        .or_else(|_| i32::try_from(wide - (1_i64 << 32)))
        .map_err(|_| ValueError::IntegerOverflow)
}

/// A value-coercion / list-parse failure — the closed set Tcl reports with
/// canonical messages, independent of any runtime's value or error type.
///
/// Downstream command logic converts this into its command-level error (e.g.
/// `tcl_cmd_core::CmdError`) with a `From` impl; the canonical wording lives
/// here once via [`ValueError::message`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueError {
    /// The value is not a wide integer (`expected integer but got "…"`).
    NotInteger(String),
    /// The value already holds a double, which `Tcl_GetWideIntFromObj`
    /// refuses as no integer without reparsing its spelling (`tclObj.c`:
    /// `expected integer but got "…"`, `TCL VALUE INTEGER`).
    DoubleNotInteger(String),
    /// A value 8.6's `Tcl_GetIntFromObj` refuses, number or not, quoted whole
    /// under `TCL VALUE INTEGER`.
    NotLong(String),
    /// The value is not a float (`expected floating-point number but got "…"`).
    NotDouble(String),
    /// A double read stopped at an invalid digit in a leading-zero octal word.
    InvalidOctalDouble(String),
    /// A double read rejects NaN. Tcl 8.5 sets only the message.
    DoubleNaN(bool),
    /// The value is not a boolean (`expected boolean value but got "…"`).
    NotBoolean(String),
    /// The value is not a well-formed list; carries the verbatim parser message
    /// (e.g. `unmatched open brace in list`).
    BadList(String),
    /// An integer operation overflowed the runtime's wide-integer range
    /// (`integer value too large to represent`). The bignum-capable runtime
    /// never raises this from [`ValueOps::int_add`] (it widens); the fixed-`i64`
    /// VM does.
    IntegerOverflow,
    /// 8.4 refuses a double C `strtod` reads only with `ERANGE`
    /// ([`crate::number::refused_range_double`]): the message and
    /// `-errorcode` [`crate::expr::errors::float_range_error`] gives
    /// (`floating-point value too large to represent`).
    FloatRange(&'static str, &'static str),
}

impl ValueError {
    /// The [`ValueError::FloatRange`] for `value`, the double `strtod`
    /// rounded an out-of-range spelling to.
    #[must_use]
    pub fn float_range(value: f64) -> Self {
        let (message, code) = crate::expr::errors::float_range_error(value);
        Self::FloatRange(message, code)
    }

    /// The canonical Tcl error message for this coercion failure.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            ValueError::NotInteger(s) => {
                format!(
                    "expected integer but got {}",
                    crate::list::describe_bad_integer(s)
                )
            }
            ValueError::DoubleNotInteger(s) | ValueError::NotLong(s) => {
                format!("expected integer but got \"{s}\"")
            }
            ValueError::NotDouble(s) => format!(
                "expected floating-point number but got {}",
                crate::list::describe_bad_number(s, crate::number::runtime_release())
            ),
            ValueError::InvalidOctalDouble(s) => format!(
                "expected floating-point number but got {}{}",
                crate::list::describe_bad_value(s),
                crate::expr::errors::BAD_OCTAL_NOTE
            ),
            ValueError::DoubleNaN(_) => crate::expr::errors::NAN_MESSAGE.to_string(),
            ValueError::NotBoolean(s) => {
                format!(
                    "expected boolean value but got {}",
                    crate::list::describe_bad_number(s, crate::number::runtime_release())
                )
            }
            ValueError::BadList(msg) => msg.clone(),
            ValueError::IntegerOverflow => crate::expr::errors::IOVERFLOW_MESSAGE.to_string(),
            ValueError::FloatRange(message, _) => (*message).to_string(),
        }
    }

    /// This refusal as `Tcl_GetIntFromObj` words it for the release this
    /// thread's runtime emulates ([`ValueError::NotLong`] in 8.6).
    #[must_use]
    pub fn of_int_read(self) -> Self {
        match self {
            ValueError::NotInteger(text)
                if crate::number::runtime_release() == Some(tcl_dialect::TclVersion::V8_6) =>
            {
                ValueError::NotLong(text)
            }
            error => error,
        }
    }

    /// The `-errorcode` C sets beside [`Self::message`]: `TclParseNumber`'s
    /// `TCL VALUE NUMBER` for an unparsable spelling, `TCL VALUE INTEGER` for
    /// a held double, `ARITH IOVERFLOW` for an integer past the wide range. A
    /// list failure's code depends on the parse fault, which
    /// [`ValueError::BadList`] no longer carries, so it has none.
    #[must_use]
    pub fn error_code(&self) -> Option<&'static str> {
        match self {
            ValueError::NotInteger(_)
            | ValueError::NotDouble(_)
            | ValueError::InvalidOctalDouble(_)
            | ValueError::NotBoolean(_) => Some("TCL VALUE NUMBER"),
            ValueError::DoubleNaN(coded) => coded.then_some(crate::expr::errors::NAN_CODE),
            ValueError::DoubleNotInteger(_) | ValueError::NotLong(_) => Some("TCL VALUE INTEGER"),
            ValueError::IntegerOverflow => Some(crate::expr::errors::IOVERFLOW_CODE),
            ValueError::FloatRange(_, code) => Some(*code),
            ValueError::BadList(_) => None,
        }
    }
}

impl core::fmt::Display for ValueError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ValueError {}

/// Tcl's dict canonicalisation rule, as slot indices — **the** implementation of
/// "first-occurrence key position, last value wins".
///
/// `keys` is one key string per key/value slot, in source order: slot `i` is
/// elements `2i` / `2i + 1` of the flat list rep, or arguments `2i` / `2i + 1`
/// of `dict create`. The result is one `(key_slot, value_slot)` entry per
/// *surviving* key, in canonical order — the slot whose key spelling and
/// position the dict keeps, and the slot whose value it keeps. With no
/// duplicate key that is `[(0, 0), (1, 1), …]`; for `a 1 b 2 a 3` it is
/// `[(0, 2), (1, 1)]`.
///
/// This is `SetDictFromAny` (`tmp/tcl9.0.4/generic/tclDictObj.c:589`) walking
/// the list rep and `Tcl_DictObjPut`ing each pair: the hash entry for a
/// repeated key already exists, so the *value* is overwritten while the entry
/// keeps its original chain position. `DictCreateCmd` walks its arguments the
/// same way, which is why one function answers for both.
///
/// Working in indices rather than values is what lets every layer share it:
/// the runtime seam ([`ValueOps::dict_pairs`]) maps them back onto its own
/// value handles, and the compile-time folders (`tcl_registry::const_fold`'s
/// `parse_dict` / `fold_dict_create`, `tcl_compiler`'s `fold_dict_create_cmd`)
/// map them onto their own strings — none of them re-derives the rule.
///
/// That mattered: the rule existed in three independent copies plus one place
/// it had been *missed*, where `dict get {a 1 a 2} a` folded to `1` while both
/// tclsh oracles say `2`. Callers must not re-implement the walk; the
/// cross-crate parity gate `dict_canonicalisation_parity` fails when a copy
/// reappears and diverges.
///
/// The odd-length check belongs to the caller: what an unpaired trailing
/// element means (an error, or a declined fold) differs per layer.
///
/// The key type is borrowed and only `Eq + Hash`, so a byte-oriented value
/// model can bind this with `&[u8]` keys as readily as a string one does with
/// `&str` — keys are compared by their exact rep either way, which is what
/// `Tcl_DictObjPut`'s hash does.
///
/// The WASM runtime's *native* dict rep (`runtime/rust/src/dict.rs`)
/// deliberately does not call this: it maintains a live key index across
/// mutation, so it canonicalises incrementally (one `Tcl_DictObjPut` per
/// insert) rather than in one walk. Its agreement with this rule is pinned by
/// its own parity test rather than by construction.
#[must_use]
pub fn canonical_dict_slots<'a, K>(keys: impl IntoIterator<Item = &'a K>) -> Vec<(usize, usize)>
where
    K: ?Sized + Eq + std::hash::Hash + 'a,
{
    // Key → its slot's position in `slots`, so a duplicate is O(1) to find: a
    // linear re-scan per element made this O(N²) on every dict operation.
    // Both containers are sized from the iterator up front — this runs on every
    // VM dict opcode, so the growth reallocations are worth avoiding.
    let keys = keys.into_iter();
    let expected = keys.size_hint().0;
    let mut first_seen: std::collections::HashMap<&'a K, usize> =
        std::collections::HashMap::with_capacity(expected);
    let mut slots: Vec<(usize, usize)> = Vec::with_capacity(expected);
    for (slot, key) in keys.enumerate() {
        if let Some(&position) = first_seen.get(key) {
            slots[position].1 = slot; // last value wins, first position kept
        } else {
            first_seen.insert(key, slots.len());
            slots.push((slot, slot));
        }
    }
    slots
}

/// Whether this host's C `long` is 64 bits, as on every 64-bit Unix; 64-bit
/// Windows and 32-bit builds have a 32-bit one.
#[must_use]
pub const fn host_long_is_wide() -> bool {
    core::mem::size_of::<core::ffi::c_long>() == 8
}

/// The value operations a Tcl command core supplies its runtime.
///
/// The shared command bodies in `tcl-cmd-core` drive these; construction,
/// shimmer caching, interning, and result-object building stay the runtime's
/// business (hence `&mut self`). Monomorphises per implementor — zero dynamic
/// dispatch, exactly like [`crate::expr::ExprOps`].
/// The canonical ordered key/value pairs of a dict, or a [`ValueError`] when the
/// backing list is odd-length. The pair type is the implementor's `Value`, so it
/// is parameterised here to keep [`ValueOps::dict_pairs`]'s signature readable.
pub type DictPairs<V> = Result<Vec<(V, V)>, ValueError>;

/// An integer's sign and magnitude for arbitrary-precision formatting.
///
/// The magnitude has no sign or radix prefix and uses lowercase digits. The
/// command core owns conversion prefixes, precision, and padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegerMagnitude {
    /// Whether the integer is negative.
    pub negative: bool,
    /// The unsigned digits in the requested radix.
    pub digits: String,
}

pub trait ValueOps {
    /// The runtime's value type (a cheap-to-clone handle).
    type Value: Clone;

    // -- construction / shimmer --

    /// A value from a borrowed string (copies).
    fn new_str(&mut self, s: &str) -> Self::Value;
    /// A Tcl string, including isolated surrogates.
    fn new_text(&mut self, text: TclText) -> Self::Value {
        self.new_str(&text.to_unicode())
    }

    /// Lossless string view for consumers processing Tcl value text.
    fn as_text(&mut self, value: &Self::Value) -> TclText {
        TclText::utf8(self.as_str(value))
    }

    /// Release-specific rules for character indexing.
    fn string_character_model(&self) -> StringCharacterModel {
        StringCharacterModel::UnicodeScalars
    }

    /// Lossless string view with the character access shimmering rules, which
    /// leave a pure byte array as it is.
    fn as_character_text(&mut self, value: &Self::Value) -> TclText {
        TclText::utf8(self.as_chars(value))
    }

    /// The value where it is stored, after what [`Self::as_character_text`]
    /// does to its type, from a runtime for which that text is a copy.
    fn stored_text(&mut self, _value: &Self::Value) -> Option<StoredText<'_>> {
        None
    }

    /// The bytes of a byte array that has no string representation (C's
    /// `TclIsPureByteArray`), which the string commands work on as bytes.
    fn pure_bytes(&mut self, _value: &Self::Value) -> Option<Rc<[u8]>> {
        None
    }

    /// A byte array. A runtime without the type spells one character a byte.
    fn new_byte_array(&mut self, bytes: &[u8]) -> Self::Value {
        self.new_text(TclText::from_codepoints(
            bytes.iter().copied().map(u32::from),
        ))
    }

    /// A string C builds as its string type rather than with no type.
    fn new_characters(&mut self, text: TclText) -> Self::Value {
        self.new_text(text)
    }

    /// The text C counts the characters of (`Tcl_GetCharLength`), which leaves
    /// a value with a string shorter than two bytes as it is.
    fn as_counted_text(&mut self, value: &Self::Value) -> TclText {
        self.as_character_text(value)
    }

    /// A value from an owned string (may avoid a copy).
    fn new_string(&mut self, s: String) -> Self::Value {
        self.new_str(&s)
    }
    /// The empty string value.
    fn empty(&mut self) -> Self::Value {
        self.new_str("")
    }
    /// A wide-integer value.
    fn new_int(&mut self, n: i64) -> Self::Value;
    /// A double value.
    fn new_double(&mut self, f: f64) -> Self::Value;
    /// A boolean value (string side canonicalises to `"0"`/`"1"`).
    fn new_bool(&mut self, b: bool) -> Self::Value;
    /// A list value from element handles.
    fn new_list(&mut self, items: Vec<Self::Value>) -> Self::Value;

    /// Keep a borrowed value handle alive across later runtime callbacks.
    ///
    /// Owning value models need no extra work. Pointer-based runtimes override
    /// this with their object reference-count increment; every successful pin
    /// must be paired with [`Self::unpin_value`], including error exits.
    fn pin_value(&mut self, _value: &Self::Value) {}

    /// Release one transient hold established by [`Self::pin_value`].
    fn unpin_value(&mut self, _value: &Self::Value) {}

    // -- string access (UTF-8; char-indexed downstream) --

    /// The string representation, generated and cached on first call
    /// (`Tcl_GetString`). Always valid UTF-8 — the seam never exposes bytes.
    fn as_str(&mut self, v: &Self::Value) -> Rc<str>;

    /// The string as a character-indexed read takes it (C's
    /// `Tcl_GetUnicodeFromObj`), which converts the value to a string. A
    /// runtime whose values keep a list's canonical status drops it here.
    fn as_chars(&mut self, v: &Self::Value) -> Rc<str> {
        self.as_str(v)
    }

    /// Whether C holds the value with no type or as its string type, as
    /// `TclStringMatchObj` asks before it reads both operands by character.
    /// A runtime that keeps no such distinction answers `false`.
    fn is_untyped_or_string(&mut self, _v: &Self::Value) -> bool {
        false
    }

    /// The character length for this runtime's selected Tcl release.
    ///
    /// Stateless adapters default to Tcl 9 scalar counting. Runtime adapters
    /// with a selectable release override this using [`string_char_len`].
    fn char_len(&mut self, v: &Self::Value) -> usize {
        self.as_str(v).chars().count()
    }

    // -- numeric / boolean coercion (closed error set) --

    /// As a wide integer (`Tcl_GetWideIntFromObj`).
    fn as_int(&mut self, v: &Self::Value) -> Result<i64, ValueError>;

    /// As a C `int` (`Tcl_GetIntFromObj`): the wide read narrowed as C
    /// narrows it ([`narrow_to_c_int`]). A runtime whose `long` read takes
    /// more than the wide range overrides this to read the way it does.
    fn as_c_int(&mut self, v: &Self::Value) -> Result<i32, ValueError> {
        narrow_to_c_int(self.as_int(v).map_err(ValueError::of_int_read)?)
    }

    /// The integer's sign and magnitude in `radix` for a bignum format path.
    ///
    /// Fixed-width value models use the wide-integer default. Bignum-capable
    /// runtimes override it so `format %llx` never narrows through `i64`.
    fn integer_magnitude(
        &mut self,
        v: &Self::Value,
        radix: Radix,
        _syntax: tcl_dialect::NumberSyntax,
    ) -> Result<IntegerMagnitude, ValueError> {
        let value = self.as_int(v)?;
        let digits = match radix {
            Radix::Bin => format!("{:b}", value.unsigned_abs()),
            Radix::Oct => format!("{:o}", value.unsigned_abs()),
            Radix::Dec => value.unsigned_abs().to_string(),
            Radix::Hex => format!("{:x}", value.unsigned_abs()),
        };
        Ok(IntegerMagnitude {
            negative: value.is_negative(),
            digits,
        })
    }

    /// Parse a `string compare`/`string equal` `-length` argument.
    ///
    /// A non-positive value disables the length limit. The default uses the
    /// runtime's wide-integer coercion; a runtime with a wider integer tower
    /// can override this to retain its distinct overflow diagnostic.
    fn string_compare_length(&mut self, v: &Self::Value) -> Result<Option<usize>, ValueError> {
        Ok(usize::try_from(self.as_int(v)?).ok())
    }

    /// Whether an index word whose value turns on the width of the host's C
    /// `long` takes the 64-bit reading: a runtime answers as C Tcl on
    /// its own host does ([`host_long_is_wide`]); a model that names no host
    /// records a decline and answers `false`.
    fn reads_a_wide_long(&mut self) -> bool {
        host_long_is_wide()
    }

    /// As a double (`Tcl_GetDoubleFromObj`).
    fn as_double(&mut self, v: &Self::Value) -> Result<f64, ValueError>;
    /// As a boolean (`Tcl_GetBooleanFromObj`).
    fn as_bool(&mut self, v: &Self::Value) -> Result<bool, ValueError>;

    // -- integer arithmetic (the value-model boundary made explicit) --

    /// Integer sum `a + b` as a fresh value (`incr`'s arithmetic step), where a
    /// `None` left operand denotes an **absent value treated as zero** — `incr`
    /// of an unset variable starts at 0.
    ///
    /// This is a seam, not a convenience: the two runtimes have **different
    /// integer towers**. The default coerces both operands to `i64` and reports
    /// [`ValueError::IntegerOverflow`] on wrap — exactly the fixed-width VM's
    /// behaviour. A runtime with arbitrary-precision integers (the WASM runtime's
    /// bignum) overrides this to widen instead of overflowing, so `incr` shared
    /// in `tcl-cmd-core` stays faithful to each runtime's number model without
    /// the core ever naming a representation. Folding the unset → zero case into
    /// the seam keeps the shared core free of a throwaway zero value (the runtime
    /// would otherwise have to refcount-release it); each implementor supplies its
    /// own zero.
    fn int_add(
        &mut self,
        a: Option<&Self::Value>,
        b: &Self::Value,
    ) -> Result<Self::Value, ValueError> {
        let x = match a {
            Some(v) => self.as_int(v)?,
            None => 0,
        };
        let y = self.as_int(b)?;
        let sum = x.checked_add(y).ok_or(ValueError::IntegerOverflow)?;
        Ok(self.new_int(sum))
    }

    // -- list (copy-on-write) --

    /// The list elements (`Tcl_ListObjGetElements`), parsing+caching on first
    /// call. Element handles are cheap clones.
    fn list_elements(&mut self, v: &Self::Value) -> Result<Vec<Self::Value>, ValueError>;

    /// The list length (`llength`). Default walks [`ValueOps::list_elements`];
    /// impls with an O(1) length override.
    fn list_len(&mut self, v: &Self::Value) -> Result<usize, ValueError> {
        Ok(self.list_elements(v)?.len())
    }

    /// The element at `i` (`lindex`), or `None` if out of range. Default clones
    /// the element vector; impls with random access override.
    fn list_index(&mut self, v: &Self::Value, i: usize) -> Result<Option<Self::Value>, ValueError> {
        Ok(self.list_elements(v)?.into_iter().nth(i))
    }

    /// Append one element (`lappend` step), copy-on-write: the default rebuilds;
    /// an impl that owns the backing vector uniquely may mutate in place.
    fn list_append(
        &mut self,
        list: Self::Value,
        item: Self::Value,
    ) -> Result<Self::Value, ValueError> {
        let mut items = self.list_elements(&list)?;
        items.push(item);
        Ok(self.new_list(items))
    }

    // -- dict (a dict is an even-length list; keys compared by string rep) --

    /// The dict's **canonical** ordered key/value pairs (`Tcl_DictObjFirst`
    /// order: first-occurrence position, last value winning on a duplicate key).
    ///
    /// The default derives this from [`ValueOps::list_elements`] + the string
    /// rep — correct for any value model (the VM's list-backed dict and the WASM
    /// runtime's `TclDict`, which shimmers to a list). An impl with a native dict
    /// rep may override for efficiency. Errors with the canonical "missing value
    /// to go with key" when the list is odd-length.
    fn dict_pairs(&mut self, v: &Self::Value) -> DictPairs<Self::Value> {
        let elems = self.list_elements(v)?;
        if elems.len() % 2 != 0 {
            return Err(ValueError::BadList(
                "missing value to go with key".to_string(),
            ));
        }
        // The canonicalisation rule itself lives in `canonical_dict_slots` —
        // this method binds it to a value model, it does not restate it.
        let keys: Vec<Rc<str>> = elems
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| self.as_str(&chunk[0]))
            .collect();
        Ok(canonical_dict_slots(keys.iter().map(AsRef::as_ref))
            .into_iter()
            .map(|(key_slot, value_slot)| {
                (
                    elems[key_slot * 2].clone(),
                    elems[value_slot * 2 + 1].clone(),
                )
            })
            .collect())
    }

    /// The value of `key` in the dict `v`. An implementation with a native dict
    /// rep overrides this, so that it need not copy the pairs.
    fn dict_lookup(
        &mut self,
        v: &Self::Value,
        key: &Self::Value,
    ) -> Result<Option<Self::Value>, ValueError> {
        let key = self.as_text(key);
        let pairs = self.dict_pairs(v)?;
        Ok(pairs
            .into_iter()
            .find_map(|(held, value)| (self.as_text(&held) == key).then_some(value)))
    }

    /// The number of keys in the dict `v`.
    fn dict_len(&mut self, v: &Self::Value) -> Result<usize, ValueError> {
        Ok(self.dict_pairs(v)?.len())
    }

    /// Retained bucket-array size for a native dict representation.
    ///
    /// Tcl hash tables grow but do not shrink, and `dict info` exposes that
    /// history. String/list-only value models return `None`; runtimes with a
    /// native dict rep override this after validating/shimmering `v`.
    fn dict_hash_bucket_count(&mut self, _v: &Self::Value) -> Result<Option<usize>, ValueError> {
        Ok(None)
    }

    /// Build a dict value from canonical key/value pairs. The default interleaves
    /// them into a list value (a dict *is* an even-length list); an impl with a
    /// native dict rep may override.
    fn new_dict(&mut self, pairs: Vec<(Self::Value, Self::Value)>) -> Self::Value {
        let mut items = Vec::with_capacity(pairs.len() * 2);
        for (k, v) in pairs {
            items.push(k);
            items.push(v);
        }
        self.new_list(items)
    }

    /// Build a native dict starting with a copied table's bucket-array size.
    ///
    /// The default has no typed hash-table representation and ignores the
    /// hint. Native dict owners override it for copy-then-transform commands
    /// such as `dict remove`, whose growth remains observable through `info`.
    fn new_dict_with_hash_bucket_count(
        &mut self,
        pairs: Vec<(Self::Value, Self::Value)>,
        _bucket_count: usize,
    ) -> Self::Value {
        self.new_dict(pairs)
    }

    // -- bytes (byte-exact; the value-representation seam for append/binary) --

    /// The value's **raw bytes**, byte-exact — unlike [`as_str`](Self::as_str) it
    /// must not lose information for a value holding non-UTF-8 data. The default
    /// reuses the (UTF-8) string rep, correct for a string-only value model (the
    /// VM's `Rc<str>`); a byte-oriented runtime (the WASM `*mut TclObj`) overrides
    /// it to return the real bytes, so a shared `append` core stays byte-exact
    /// (`append data $binary` must not corrupt a byte > 127).
    fn as_bytes(&mut self, v: &Self::Value) -> Rc<[u8]> {
        Rc::from(self.as_str(v).as_bytes())
    }

    /// A value from raw bytes. The default routes through
    /// [`new_string`](Self::new_string) (lossy for non-UTF-8 on a string-only
    /// model, but such a runtime only ever builds from valid UTF-8); a byte
    /// runtime overrides it to be byte-exact.
    fn new_bytes(&mut self, bytes: &[u8]) -> Self::Value {
        self.new_string(String::from_utf8_lossy(bytes).into_owned())
    }

    // -- copy-on-write escape hatches (amortised in-place growth) --

    /// Try to append `bytes` to `v`'s value **in place** (amortised growth),
    /// returning whether it happened. A runtime whose object can be grown when
    /// unshared (the WASM `*mut TclObj`) overrides this; the default (the
    /// `Rc`-handle VM) returns `false`, signalling the caller to build a fresh
    /// value. This makes the COW asymmetry an explicit capability rather than a
    /// hidden `strong_count` assumption — and keeps `append` amortised O(1) per
    /// byte rather than O(n²) over a building loop.
    fn try_append_bytes_in_place(&mut self, _v: &mut Self::Value, _bytes: &[u8]) -> bool {
        false
    }

    /// Try to append `item` to `list`'s list value **in place** (the `lappend`
    /// analogue of [`try_append_bytes_in_place`](Self::try_append_bytes_in_place)),
    /// returning whether it happened. The default returns `false` (the VM
    /// rebuilds); a runtime owning the backing vector uniquely overrides it.
    fn try_list_append_in_place(&mut self, _list: &mut Self::Value, _item: &Self::Value) -> bool {
        false
    }

    /// Make `value` the element of `list` that `path` leads to, an index a
    /// level, one equal to a level's length appending to it. Every level the
    /// path enters is a list already read, and each of its indices in range.
    /// The default builds each level afresh; a runtime that can change an
    /// unshared list in place overrides it.
    fn set_list_element(&mut self, list: &mut Self::Value, path: &[usize], value: Self::Value) {
        // Without recursing, so a long path costs no native stack.
        let mut levels = Vec::with_capacity(path.len());
        let mut current = Some(list.clone());
        for &at in path {
            let elements = current
                .and_then(|level| self.list_elements(&level).ok())
                .unwrap_or_default();
            current = elements.get(at).cloned();
            levels.push((elements, at));
        }
        *list = value;
        for (mut elements, at) in levels.into_iter().rev() {
            if at == elements.len() {
                elements.push(list.clone());
            } else {
                elements[at] = list.clone();
            }
            *list = self.new_list(elements);
        }
    }

    // -- the embedder's value-size limit --

    /// The byte length no single value may exceed, when an embedder has set
    /// one. The default (no limit) lets a builder skip measuring altogether.
    fn value_size_limit(&self) -> Option<u64> {
        None
    }

    /// The byte length `v` has, or would have once rendered, measured no
    /// further than just past `cap`. A runtime overrides this to measure a
    /// list or dict through its elements rather than render it: rendering is
    /// itself an allocation the limit must see first.
    fn measure_value(&mut self, v: &Self::Value, cap: u64) -> u64 {
        let _ = cap;
        self.as_str(v).len() as u64
    }

    /// Admit a value of `bytes` bytes about to be built, or refuse it — and
    /// record the refusal as the evaluation's breach — when it is over
    /// [`value_size_limit`](Self::value_size_limit).
    fn admit_value_bytes(&mut self, bytes: u64) -> bool {
        self.value_size_limit().is_none_or(|limit| bytes <= limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string-backed `ValueOps` model: every value is an `Rc<str>`; lists are
    /// whitespace-separated words. Enough to drive every default-method body in
    /// the seam. Expected results below were cross-checked against `tclsh9.0`
    /// (and `tclsh8.6` where the two agree) so the shared logic matches C Tcl.
    #[derive(Default)]
    struct Strs;

    impl ValueOps for Strs {
        type Value = Rc<str>;

        fn new_str(&mut self, s: &str) -> Rc<str> {
            Rc::from(s)
        }
        fn new_int(&mut self, n: i64) -> Rc<str> {
            Rc::from(n.to_string().as_str())
        }
        fn new_double(&mut self, f: f64) -> Rc<str> {
            Rc::from(f.to_string().as_str())
        }
        fn new_bool(&mut self, b: bool) -> Rc<str> {
            Rc::from(if b { "1" } else { "0" })
        }
        fn new_list(&mut self, items: Vec<Rc<str>>) -> Rc<str> {
            Rc::from(
                items
                    .iter()
                    .map(std::convert::AsRef::as_ref)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .as_str(),
            )
        }
        fn as_str(&mut self, v: &Rc<str>) -> Rc<str> {
            v.clone()
        }
        fn as_int(&mut self, v: &Rc<str>) -> Result<i64, ValueError> {
            v.parse::<i64>()
                .map_err(|_| ValueError::NotInteger(v.to_string()))
        }
        fn as_double(&mut self, v: &Rc<str>) -> Result<f64, ValueError> {
            v.parse::<f64>()
                .map_err(|_| ValueError::NotDouble(v.to_string()))
        }
        fn as_bool(&mut self, v: &Rc<str>) -> Result<bool, ValueError> {
            // The boolean-context acceptor (words by prefix, else any
            // number vs zero) — the mock must honour the real contract.
            crate::boolean::truthiness(v).ok_or_else(|| ValueError::NotBoolean(v.to_string()))
        }
        fn list_elements(&mut self, v: &Rc<str>) -> Result<Vec<Rc<str>>, ValueError> {
            Ok(v.split_whitespace().map(Rc::from).collect())
        }
    }

    #[test]
    fn construction_defaults() {
        let mut o = Strs;
        // new_string defaults through new_str; empty is "".
        assert_eq!(o.new_string("hi".to_string()).as_ref(), "hi");
        assert_eq!(o.empty().as_ref(), "");
        assert_eq!(o.new_int(42).as_ref(), "42");
        assert_eq!(o.new_bool(true).as_ref(), "1");
        assert_eq!(o.new_bool(false).as_ref(), "0");
    }

    #[test]
    fn char_len_counts_code_points() {
        // tclsh9.0: `string length héllo` == 5 (code points), not bytes.
        let mut o = Strs;
        let v = o.new_str("héllo");
        assert_eq!(o.char_len(&v), 5);
        let ascii = o.new_str("abc");
        assert_eq!(o.char_len(&ascii), 3);
    }

    #[test]
    fn release_length_distinguishes_supplementary_characters() {
        let value = "A\u{1f600}B";
        assert_eq!(string_char_len(value, TclVersion::V8_6), 4);
        assert_eq!(string_char_len(value, TclVersion::V9_0), 3);
    }

    #[test]
    fn int_add_default_and_unset_is_zero() {
        let mut o = Strs;
        let three = o.new_int(3);
        let four = o.new_int(4);
        // 3 + 4 == 7.
        assert_eq!(o.int_add(Some(&three), &four).unwrap().as_ref(), "7");
        // `incr` of an unset variable starts at 0: None + 4 == 4.
        assert_eq!(o.int_add(None, &four).unwrap().as_ref(), "4");
    }

    #[test]
    fn int_add_overflow_is_reported() {
        let mut o = Strs;
        let max = o.new_int(i64::MAX);
        let one = o.new_int(1);
        // i64::MAX + 1 overflows the fixed-width tower.
        assert_eq!(
            o.int_add(Some(&max), &one),
            Err(ValueError::IntegerOverflow)
        );
    }

    #[test]
    fn int_add_propagates_coercion_error() {
        let mut o = Strs;
        let bad = o.new_str("zzz");
        let one = o.new_int(1);
        assert!(matches!(
            o.int_add(Some(&bad), &one),
            Err(ValueError::NotInteger(_))
        ));
    }

    #[test]
    fn list_len_index_append_defaults() {
        let mut o = Strs;
        let list = o.new_str("a b c");
        // llength {a b c} == 3.
        assert_eq!(o.list_len(&list).unwrap(), 3);
        // lindex {a b c} 1 == b; out-of-range is None.
        assert_eq!(o.list_index(&list, 1).unwrap().unwrap().as_ref(), "b");
        assert!(o.list_index(&list, 9).unwrap().is_none());
        // lappend {a b} c == "a b c".
        let two = o.new_str("a b");
        let c = o.new_str("c");
        assert_eq!(o.list_append(two, c).unwrap().as_ref(), "a b c");
    }

    #[test]
    fn dict_pairs_even_odd_and_dedup() {
        let mut o = Strs;
        // Even-length list → pairs in first-occurrence order.
        let d = o.new_str("a 1 b 2");
        let pairs = o.dict_pairs(&d).unwrap();
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].0.as_ref(), "a");
        assert_eq!(pairs[0].1.as_ref(), "1");
        assert_eq!(pairs[1].0.as_ref(), "b");
        // Duplicate key: last value wins, original position kept (tclsh
        // `dict create a 1 a 2` → `a 2`).
        let dup = o.new_str("a 1 a 2");
        let dp = o.dict_pairs(&dup).unwrap();
        assert_eq!(dp.len(), 1);
        assert_eq!(dp[0].0.as_ref(), "a");
        assert_eq!(dp[0].1.as_ref(), "2");
        // Odd-length list → the canonical "missing value to go with key" error.
        let odd = o.new_str("a 1 b");
        assert_eq!(
            o.dict_pairs(&odd),
            Err(ValueError::BadList(
                "missing value to go with key".to_string()
            ))
        );
    }

    #[test]
    fn new_dict_interleaves_pairs() {
        let mut o = Strs;
        let pairs = vec![
            (o.new_str("k1"), o.new_str("v1")),
            (o.new_str("k2"), o.new_str("v2")),
        ];
        assert_eq!(o.new_dict(pairs).as_ref(), "k1 v1 k2 v2");
    }

    #[test]
    fn bytes_defaults_round_trip_utf8() {
        let mut o = Strs;
        let v = o.new_str("abc");
        assert_eq!(o.as_bytes(&v).as_ref(), b"abc");
        // new_bytes routes through new_string (UTF-8).
        assert_eq!(o.new_bytes(b"xyz").as_ref(), "xyz");
    }

    #[test]
    fn cow_escape_hatches_default_false() {
        let mut o = Strs;
        let mut v = o.new_str("a");
        let extra = o.new_str("b");
        assert!(!o.try_append_bytes_in_place(&mut v, b"bc"));
        let mut list = o.new_str("a b");
        assert!(!o.try_list_append_in_place(&mut list, &extra));
    }

    #[test]
    fn value_error_messages_match_tclsh() {
        // Verified against tclsh8.6 / tclsh9.0 (identical):
        //   incr of non-int       → expected integer but got "zzz"
        //   double("xx")          → expected floating-point number but got "xx"
        //   if {"notbool"}        → expected boolean value but got "notbool"
        //   llength "{"           → unmatched open brace in list
        //   i64 overflow          → integer value too large to represent
        assert_eq!(
            ValueError::NotInteger("zzz".to_string()).message(),
            "expected integer but got \"zzz\""
        );
        assert_eq!(
            ValueError::NotDouble("xx".to_string()).message(),
            "expected floating-point number but got \"xx\""
        );
        assert_eq!(
            ValueError::NotBoolean("notbool".to_string()).message(),
            "expected boolean value but got \"notbool\""
        );
        assert_eq!(
            ValueError::BadList("unmatched open brace in list".to_string()).message(),
            "unmatched open brace in list"
        );
        assert_eq!(
            ValueError::IntegerOverflow.message(),
            "integer value too large to represent"
        );
        let underflow = ValueError::float_range(0.0);
        assert_eq!(
            underflow.message(),
            "floating-point value too small to represent"
        );
        assert_eq!(
            underflow.error_code(),
            Some("ARITH UNDERFLOW {floating-point value too small to represent}")
        );
        assert_eq!(
            ValueError::float_range(5e-324).message(),
            "floating-point value too large to represent"
        );
        // Display routes through message().
        assert_eq!(
            format!("{}", ValueError::IntegerOverflow),
            "integer value too large to represent"
        );
    }
}
