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

//! The VM value model — an idiomatic `Rc`-based dual-rep value reproducing Tcl
//! shimmering *behaviourally* without the 24-byte wasm32 ABI layout.
//!
//! A [`Value`] is a cheap-to-clone handle (`Rc` bump). It caches a lazily
//! generated string rep alongside a typed internal rep; reading a typed
//! accessor parses-and-caches (string→typed), `to_str` generates-and-caches
//! (typed→string). `Rc` strong-count is the shared/unshared signal for the
//! copy-on-write list ops. See the steering doc §4b.

#![allow(clippy::cast_precision_loss)] // i64→f64 numeric coercion is intentional

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use tcl_cmd_core::path::NormalisedPath;
use tcl_core_types::RecursionLimit;
use tcl_runtime_api::CommandEvaluation;
use tcl_syntax::list;
use tcl_syntax::number::{self, DoubleReadBack, Number, reads::NumberRead};
use tcl_syntax::text::TclText;
use tcl_syntax::value::ValueError;

use crate::error::TclError;

mod dict;

pub(crate) use dict::DictPathError;
use dict::DictRep;

/// Depth cap for [`Value::to_str`]'s descent into nested `IntRep::List`
/// children. A plain `for {set i 0} {$i<N} {incr i} {set v
/// [list $v]}` loop builds a value that nests one list inside another N
/// times; forcing its string form (`string length $v`, `puts $v`, a
/// comparison, …) with no depth cap would recurse once per nesting level
/// — no `{*}` tricks needed, `dict`'s printing shares this path (a dict is
/// represented as a list here too). Empirically, unguarded input overflows
/// the native stack (SIGABRT) between
/// depth 1200 and 1250 on a 2 MiB thread (`cargo test`'s per-test default).
/// 256 leaves better than 4x margin under that measured crash floor while
/// staying far past any realistic nested-list depth. Past the cap, a
/// nested list element is rendered as [`TOO_DEEPLY_NESTED_PLACEHOLDER`]
/// instead of its true (recursively generated) string — see
/// [`Value::text_at_depth`].
const MAX_LIST_TO_STR_DEPTH: RecursionLimit = RecursionLimit(256);

/// The placeholder text substituted for a nested list element past
/// [`MAX_LIST_TO_STR_DEPTH`] — see [`Value::text_at_depth`]. Passed
/// through [`list::join_list`] like any other element, so it is quoted
/// exactly as safely as real data would be.
const TOO_DEEPLY_NESTED_PLACEHOLDER: &str = "<list too deeply nested to render, see issue #996>";

/// A Tcl value handle. Cloning bumps an `Rc`; the underlying object is shared.
#[derive(Clone)]
pub struct Value(Rc<Obj>);

struct Obj {
    /// Cached string rep (Tcl `bytes`). `None` until first generated from a
    /// typed rep. `RefCell` so a read can lazily cache without `&mut`.
    string: RefCell<Option<TclText>>,
    /// Typed internal rep; `RefCell` so a value can shimmer in place.
    intrep: RefCell<IntRep>,
    /// The bytes a typed value measured to ([`Value::measured_bytes`]),
    /// [`UNMEASURED`] until first asked. A value never changes what it
    /// renders to, so the answer holds for its lifetime and each value is
    /// measured once however often a limit asks.
    measure: Cell<u64>,
    /// Whether C would hold the value as its string type (`tclStringType`,
    /// what `Tcl_GetUnicodeFromObj` converts a value to) rather than with no
    /// type or another. A string command reading by character sets it and a
    /// list, dict or number read clears it, as each replaces C's type.
    string_typed: Cell<bool>,
}

/// The literal words compiled code pushes, one object per text however many
/// units push it, as C's interp literal table (`TclRegisterLiteral`) shares
/// them: what one use of a literal does to its type, a later use sees. An
/// object lives while a unit that pushed it keeps it.
#[derive(Default)]
pub(crate) struct LiteralTable {
    objects: std::collections::HashMap<Rc<str>, std::rc::Weak<Obj>>,
    /// The size at which the next push sweeps the objects no unit keeps.
    sweep_at: usize,
}

impl LiteralTable {
    /// The object for the literal `text`.
    pub(crate) fn literal(&mut self, text: &str) -> Value {
        if let Some(obj) = self.objects.get(text).and_then(std::rc::Weak::upgrade) {
            return Value(obj);
        }
        if self.objects.len() >= self.sweep_at {
            self.objects.retain(|_, obj| obj.strong_count() > 0);
            self.sweep_at = (self.objects.len() * 2).max(64);
        }
        let value = Value::string(text);
        self.objects.insert(Rc::from(text), Rc::downgrade(&value.0));
        value
    }
}

/// [`Obj::measure`] before the value is first measured.
const UNMEASURED: u64 = u64::MAX;

/// The typed internal representation — a closed enum (the VM does not need open
/// extension `Tcl_ObjType`s short-term).
#[derive(Clone)]
enum IntRep {
    /// No typed rep: the value *is* its string (string is always `Some`).
    Str,
    /// Text that `append` grows in place. The value has no string beside it:
    /// its first read makes it [`IntRep::Str`].
    Growing(String),
    /// A normalised path whose original spelling is cached separately.
    Path(Rc<NormalisedPath>),
    /// A byte array, whose string has one character a byte.
    Bytes(Rc<[u8]>),
    /// A wide integer.
    Int(i64),
    /// A double.
    Double(f64),
    /// A boolean (canonicalises to `"0"`/`"1"` string-side).
    Bool(bool),
    /// A list (`Rc` for O(1) clone + copy-on-write) whose string, if it has
    /// one, was generated from it: a canonical list (`TclListObjIsCanonical`).
    List(Rc<Vec<Value>>),
    /// A list read from the string the value keeps, which need not be the
    /// list's canonical spelling. Where the value is [`Obj::string_typed`], it
    /// is no list to C, and these are the elements its string had last.
    ParsedList(Rc<Vec<Value>>),
    /// A dictionary.
    Dict(Rc<DictRep>),
}

/// Whether `items` are as a parse of their list's string makes them.
fn are_plain_strings(items: &[Value]) -> bool {
    items.iter().all(|item| {
        !item.is_string_typed()
            && matches!(&*item.0.intrep.borrow(), IntRep::Str)
            && item.0.string.borrow().is_some()
    })
}

impl Value {
    fn from_parts(string: Option<TclText>, intrep: IntRep) -> Self {
        Self(Rc::new(Obj {
            string: RefCell::new(string),
            intrep: RefCell::new(intrep),
            measure: Cell::new(UNMEASURED),
            string_typed: Cell::new(false),
        }))
    }

    /// A pure-string value.
    pub fn string(s: impl Into<Rc<str>>) -> Self {
        Self::text(TclText::utf8(s))
    }

    /// A Tcl string, including isolated surrogates.
    pub(crate) fn text(text: TclText) -> Self {
        Self::from_parts(Some(text), IntRep::Str)
    }

    /// A string C holds as its string type.
    pub(crate) fn characters(text: TclText) -> Self {
        let value = Self::text(text);
        value.0.string_typed.set(true);
        value
    }

    /// A byte array.
    pub(crate) fn byte_array(bytes: &[u8]) -> Self {
        Self::from_parts(None, IntRep::Bytes(Rc::from(bytes)))
    }

    /// The bytes of a byte array, whether or not it has a string.
    pub(crate) fn held_bytes(&self) -> Option<Rc<[u8]>> {
        match &*self.0.intrep.borrow() {
            IntRep::Bytes(bytes) => Some(Rc::clone(bytes)),
            _ => None,
        }
    }

    /// The bytes of a byte array with no string (`TclIsPureByteArray`).
    pub(crate) fn pure_bytes(&self) -> Option<Rc<[u8]>> {
        if self.0.string.borrow().is_some() {
            return None;
        }
        self.held_bytes()
    }

    /// The concatenation `INST_STR_CONCAT1` makes (`TclStringCat` from 9.0,
    /// which builds a string-typed value).
    pub(crate) fn concatenate(parts: &[Self], release: tcl_dialect::TclVersion) -> Self {
        let arrays: Vec<Rc<[u8]>> = parts.iter().filter_map(Self::pure_bytes).collect();
        let binary = !arrays.is_empty()
            && parts
                .iter()
                .all(|part| part.pure_bytes().is_some() || part.to_text().as_bytes().is_empty());
        if binary {
            return Self::byte_array(&arrays.concat());
        }
        let mut bytes = Vec::new();
        for part in parts {
            bytes.extend_from_slice(part.to_text().as_bytes());
        }
        let text = TclText::from_bytes(bytes);
        if release >= tcl_dialect::TclVersion::V9_0 {
            Self::characters(text)
        } else {
            Self::text(text)
        }
    }

    /// The empty string.
    #[must_use]
    pub fn empty() -> Self {
        Self::string("")
    }

    /// A wide-integer value.
    #[must_use]
    pub fn int(n: i64) -> Self {
        Self::from_parts(None, IntRep::Int(n))
    }

    /// A double value.
    #[must_use]
    pub fn double(f: f64) -> Self {
        Self::from_parts(None, IntRep::Double(f))
    }

    /// A boolean value.
    #[must_use]
    pub fn bool(b: bool) -> Self {
        Self::from_parts(None, IntRep::Bool(b))
    }

    /// A list value.
    #[must_use]
    pub fn list(items: Vec<Value>) -> Self {
        Self::from_parts(None, IntRep::List(Rc::new(items)))
    }

    /// The string representation, generating and caching it from the typed rep
    /// on first call (Tcl's `Tcl_GetString` / lazy `updateStringProc`).
    #[must_use]
    pub fn to_str(&self) -> Rc<str> {
        self.to_text().to_unicode()
    }

    /// The Tcl string representation, preserving its bytes.
    #[must_use]
    pub fn to_text(&self) -> TclText {
        self.text_at_depth(0).0
    }

    /// [`Value::to_str`]'s recursive engine, with an explicit nesting-depth
    /// parameter (see [`MAX_LIST_TO_STR_DEPTH`]). `depth` is
    /// this value's nesting level within the *current* top-level `to_str()`
    /// call (0 at the root). Returns the string alongside whether rendering
    /// it anywhere in this subtree hit the depth cap — when it did, the
    /// result must not be cached (`self.0.string`): the same shared `Rc<Obj>`
    /// may also be reachable directly (or at a shallower offset) from
    /// elsewhere, where a fresh call starting back at depth 0 could
    /// legitimately render it in full, and caching the truncated result
    /// here would wrongly leak into that unrelated call. A value entirely
    /// within the cap is unaffected either way — same output, same caching
    /// — as the pre-fix implementation.
    fn text_at_depth(&self, depth: u32) -> (TclText, bool) {
        if let Some(text) = self.0.string.borrow().as_ref() {
            return (text.clone(), false);
        }
        let mut grown = false;
        let (generated, past_cap) = match &*self.0.intrep.borrow() {
            IntRep::Growing(text) => {
                grown = true;
                (TclText::utf8(text.as_str()), false)
            }
            IntRep::Str => (TclText::from(""), false),
            IntRep::Path(path) => (TclText::from_bytes(path.bytes().to_vec()), false),
            IntRep::Bytes(bytes) => (bytes_text(bytes), false),
            IntRep::Int(n) => (TclText::utf8(number::print_wide(*n)), false),
            IntRep::Double(f) => (TclText::utf8(number::print_double(*f)), false),
            IntRep::Bool(b) => (TclText::from(if *b { "1" } else { "0" }), false),
            IntRep::List(items) | IntRep::ParsedList(items) => {
                Self::render_list(items.iter(), depth)
            }
            IntRep::Dict(dict) => {
                Self::render_list(dict.pairs.iter().flat_map(|(k, v)| [k, v]), depth)
            }
        };
        if !past_cap {
            *self.0.string.borrow_mut() = Some(generated.clone());
        }
        if grown {
            *self.0.intrep.borrow_mut() = IntRep::Str;
        }
        (generated, past_cap)
    }

    fn render_list<'a>(values: impl Iterator<Item = &'a Self>, depth: u32) -> (TclText, bool) {
        if MAX_LIST_TO_STR_DEPTH.exceeded(depth) {
            return (TclText::from(TOO_DEEPLY_NESTED_PLACEHOLDER), true);
        }
        let mut bytes = Vec::new();
        let mut past_cap = false;
        for (index, value) in values.enumerate() {
            if index > 0 {
                bytes.push(b' ');
            }
            let (text, capped) = value.text_at_depth(depth + 1);
            past_cap |= capped;
            list::append_list_element(&mut bytes, text.as_bytes(), index == 0);
        }
        (TclText::from_bytes(bytes), past_cap)
    }

    /// The double this value already holds, with no string read: an object a
    /// computation made rather than text a conversion has yet to check.
    pub(crate) fn double_rep(&self) -> Option<f64> {
        match &*self.0.intrep.borrow() {
            IntRep::Double(f) => Some(*f),
            _ => None,
        }
    }

    /// The double a double read takes from the number this value already
    /// holds, with no string read: a held double, or a held wide integer
    /// where the release widens it ([`number::double_read_widens_held_int`]).
    pub(crate) fn held_number_double(&self) -> Option<f64> {
        match &*self.0.intrep.borrow() {
            IntRep::Double(f) => Some(*f),
            IntRep::Int(n) if number::double_read_widens_held_int() => Some(*n as f64),
            _ => None,
        }
    }

    /// The value as a wide integer (`Tcl_GetWideIntFromObj`), caching the typed
    /// rep when it parses from the string side. A failure carries C's message
    /// and `-errorcode`: an integer past the wide range is `ARITH IOVERFLOW`, a
    /// double is refused under `TCL VALUE INTEGER` and anything else under
    /// `TCL VALUE NUMBER`.
    pub fn as_int(&self) -> Result<i64, TclError> {
        let holds_double = match &*self.0.intrep.borrow() {
            IntRep::Int(n) => {
                self.0.string_typed.set(false);
                return Ok(*n);
            }
            IntRep::Bool(b) => {
                self.0.string_typed.set(false);
                return Ok(i64::from(*b));
            }
            IntRep::Double(_) => true,
            IntRep::Str
            | IntRep::Growing(_)
            | IntRep::Bytes(_)
            | IntRep::Path(_)
            | IntRep::List(_)
            | IntRep::ParsedList(_)
            | IntRep::Dict(_) => false,
        };
        let s = self.to_str();
        match number::parse_whole(&s) {
            Some(Number::Int(n)) => {
                *self.0.intrep.borrow_mut() = IntRep::Int(n);
                self.0.string_typed.set(false);
                Ok(n)
            }
            Some(Number::Big { .. }) => Err(TclError::with_error_code(
                tcl_syntax::expr::errors::IOVERFLOW_MESSAGE,
                tcl_syntax::expr::errors::IOVERFLOW_CODE,
            )),
            _ if holds_double => Err(TclError::with_error_code(
                format!("expected integer but got \"{s}\""),
                "TCL VALUE INTEGER",
            )),
            _ => Err(TclError::with_error_code(
                format!(
                    "expected integer but got {}",
                    list::describe_bad_integer(&s)
                ),
                "TCL VALUE NUMBER",
            )),
        }
    }

    /// The wide integer this value holds as its internal rep, read without its
    /// string: 8.4 and 8.5 spell a held `INT64_MIN` `-8`.
    pub(crate) fn held_int(&self) -> Option<i64> {
        match &*self.0.intrep.borrow() {
            IntRep::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// Whether the value holds an integer as its internal rep.
    pub(crate) fn holds_integer(&self) -> bool {
        matches!(&*self.0.intrep.borrow(), IntRep::Int(_) | IntRep::Bool(_))
    }

    /// The value as a C `int` (`Tcl_GetIntFromObj`): [`Self::as_int`] narrowed
    /// as C narrows it ([`tcl_syntax::value::narrow_to_c_int`]), so
    /// `4294967295` reads -1 and `4294967296` is the overflow.
    pub fn as_c_int(&self) -> Result<i32, TclError> {
        tcl_syntax::value::narrow_to_c_int(self.as_int()?).map_err(|_| {
            TclError::with_error_code(
                tcl_syntax::expr::errors::IOVERFLOW_MESSAGE,
                tcl_syntax::expr::errors::IOVERFLOW_CODE,
            )
        })
    }

    /// The value truncated to a 64-bit wide (`wide()`): an in-range integer
    /// as-is, else a bignum literal reduced modulo 2^64 and bit-cast to `i64`
    /// (two's-complement wrap — what C's `wide()` does, e.g.
    /// `wide(0x8000000000000000)` is `-9223372036854775808`). The VM has no
    /// arbitrary-precision rep, so this is the truncating window onto one.
    pub fn as_wide(&self) -> Result<i64, TclError> {
        if let Ok(n) = self.as_int() {
            return Ok(n);
        }
        let s = self.to_str();
        if let Some(Number::Big {
            negative,
            radix,
            digits,
        }) = number::parse_whole(&s)
        {
            let base = radix as u32;
            let mut acc: u64 = 0;
            for ch in digits.chars() {
                let d = ch.to_digit(base).unwrap_or(0);
                acc = acc.wrapping_mul(u64::from(base)).wrapping_add(u64::from(d));
            }
            let signed = acc.cast_signed();
            return Ok(if negative {
                signed.wrapping_neg()
            } else {
                signed
            });
        }
        Err(TclError::new(format!("expected integer but got \"{s}\"")))
    }

    /// The value as a 128-bit integer, parsing an out-of-`i64`-range integer
    /// literal whose magnitude fits `i128`. This is the VM's bounded stand-in
    /// for Tcl's arbitrary-precision integers: it covers the common large-value
    /// range (`2**70`, `10**21`, …) so `expr`/`mathop` arithmetic promotes on
    /// `i64` overflow instead of wrapping. `None` for non-integers or magnitudes
    /// beyond `i128`.
    #[must_use]
    pub fn as_i128(&self) -> Option<i128> {
        if let Ok(n) = self.as_int() {
            return Some(i128::from(n));
        }
        let s = self.to_str();
        if let Some(Number::Big {
            negative,
            radix,
            digits,
        }) = number::parse_whole(&s)
        {
            let base = radix as u32;
            let mut acc: u128 = 0;
            for ch in digits.chars() {
                let d = ch.to_digit(base)?;
                acc = acc
                    .checked_mul(u128::from(base))?
                    .checked_add(u128::from(d))?;
            }
            let mag = i128::try_from(acc).ok()?;
            return Some(if negative { -mag } else { mag });
        }
        None
    }

    /// The value as a double (`Tcl_GetDoubleFromObj`).
    pub fn as_double(&self) -> Result<f64, TclError> {
        if let Some(value) = self.held_double_for_read() {
            return Ok(value);
        }
        let s = self.to_str();
        if let Some(value) = number::refused_range_double(&s, number::runtime_syntax()) {
            let (message, code) = tcl_syntax::expr::errors::float_range_error(value);
            return Err(TclError::with_error_code(message, code));
        }
        match number::parse_whole(&s) {
            Some(Number::Int(n)) => Ok(n as f64),
            Some(Number::Double(f)) => {
                *self.0.intrep.borrow_mut() = IntRep::Double(f);
                self.0.string_typed.set(false);
                Ok(f)
            }
            _ => Err(TclError::new(format!(
                "expected floating-point number but got {}",
                list::describe_bad_number(&s, number::runtime_release())
            ))),
        }
    }

    pub(crate) fn command_double(&self) -> Result<f64, ValueError> {
        let reader = NumberRead::for_runtime();
        if let Some(value) = self.held_double_for_read() {
            reader.held_double(value)
        } else {
            reader.command_double(&self.to_str())
        }
    }

    fn held_double_for_read(&self) -> Option<f64> {
        self.held_number_double()
            .or_else(|| match &*self.0.intrep.borrow() {
                IntRep::Bool(b) => Some(f64::from(i32::from(*b))),
                _ => None,
            })
    }

    /// The value as a boolean (`Tcl_GetBooleanFromObj`).
    pub fn as_bool(&self) -> Result<bool, TclError> {
        match &*self.0.intrep.borrow() {
            IntRep::Bool(b) => return Ok(*b),
            IntRep::Int(n) => return Ok(*n != 0),
            IntRep::Double(f) => return Ok(*f != 0.0),
            IntRep::Str
            | IntRep::Growing(_)
            | IntRep::Bytes(_)
            | IntRep::Path(_)
            | IntRep::List(_)
            | IntRep::ParsedList(_)
            | IntRep::Dict(_) => {}
        }
        let s = self.to_str();
        if let Some(num) = number::parse_whole(&s) {
            return match num {
                Number::Int(n) => Ok(n != 0),
                Number::Double(f) => Ok(f != 0.0),
                // A parsed `Big` is beyond `i64`, hence never zero.
                Number::Big { .. } => Ok(true),
                Number::Nan { .. } if number::classic_nan(&s).is_some() => Ok(true),
                // NaN is a domain error in a boolean context (tclsh 8.6/9.0:
                // "floating point value is Not a Number"), never truthy.
                Number::Nan { .. } => Err(TclError::with_error_code(
                    "floating point value is Not a Number",
                    "TCL VALUE DOUBLE NAN",
                )),
            };
        }
        // 8.4 reads any number with `strtod`, a bad octal in decimal.
        if number::runtime_release() == Some(tcl_dialect::TclVersion::V8_4)
            && let Ok(f) = NumberRead::for_runtime().double_word(&s)
        {
            *self.0.intrep.borrow_mut() = IntRep::Double(f);
            self.0.string_typed.set(false);
            return Ok(f != 0.0);
        }
        // The canonical word acceptor (`ParseBoolean`, tclObj.c): any
        // unambiguous case-insensitive prefix of the six boolean words —
        // one home in `tcl_syntax::boolean`, oracle-table-pinned.
        match tcl_syntax::boolean::parse_boolean_word(&s) {
            Some(b) => Ok(b),
            None => Err(TclError::with_error_code(
                format!(
                    "expected boolean value but got {}",
                    list::describe_bad_number(&s, number::runtime_release())
                ),
                "TCL VALUE NUMBER",
            )),
        }
    }

    /// The value as a list of elements (`Tcl_ListObjGetElements`), caching the
    /// typed rep on first parse.
    pub fn as_list(&self) -> Result<Rc<Vec<Value>>, TclError> {
        let items = self.list_rep()?;
        self.0.string_typed.set(false);
        Ok(items)
    }

    /// The elements if this object already holds a list representation.
    #[must_use]
    pub fn existing_list(&self) -> Option<Rc<Vec<Value>>> {
        self.held_elements().filter(|_| !self.is_string_typed())
    }

    fn held_elements(&self) -> Option<Rc<Vec<Self>>> {
        match &*self.0.intrep.borrow() {
            IntRep::List(items) | IntRep::ParsedList(items) => Some(Rc::clone(items)),
            _ => None,
        }
    }

    /// Append `items` in place, as `Tcl_ListObjAppendElement` does to an
    /// unshared list. `false`, with nothing changed, for a shared value or one
    /// that does not hold a list.
    pub(crate) fn extend_list(&mut self, items: &[Self]) -> bool {
        let Some(obj) = Rc::get_mut(&mut self.0) else {
            return false;
        };
        let intrep = obj.intrep.get_mut();
        let (IntRep::List(held) | IntRep::ParsedList(held)) = intrep else {
            return false;
        };
        if obj.string_typed.get() && !are_plain_strings(held) {
            return false;
        }
        let mut held = std::mem::take(held);
        Rc::make_mut(&mut held).extend_from_slice(items);
        *intrep = IntRep::List(held);
        *obj.string.get_mut() = None;
        obj.measure.set(UNMEASURED);
        obj.string_typed.set(false);
        true
    }

    /// Append `texts` in place, as `Tcl_AppendObjToObj` does to an unshared
    /// string. `false`, with nothing changed, for a shared value, one that
    /// holds another type, or where nothing would be appended.
    pub(crate) fn extend_text(&mut self, texts: &[Self]) -> bool {
        let Some(obj) = Rc::get_mut(&mut self.0) else {
            return false;
        };
        let texts: Vec<TclText> = texts.iter().map(Self::to_text).collect();
        let Some(texts) = texts
            .iter()
            .map(TclText::as_utf8)
            .collect::<Option<Vec<&str>>>()
        else {
            return false;
        };
        let added: usize = texts.iter().map(|text| text.len()).sum();
        if added == 0 {
            return false;
        }
        let intrep = obj.intrep.get_mut();
        if matches!(intrep, IntRep::Str) {
            let string = obj.string.get_mut();
            let Some(text) = string.as_ref().and_then(TclText::as_utf8) else {
                return false;
            };
            let mut grown = String::with_capacity(text.len() + added);
            grown.push_str(text);
            *string = None;
            *intrep = IntRep::Growing(grown);
        }
        let IntRep::Growing(grown) = intrep else {
            return false;
        };
        for text in texts {
            grown.push_str(text);
        }
        obj.measure.set(UNMEASURED);
        obj.string_typed.set(true);
        true
    }

    /// Make `value` the element that `path` leads to, an index a level, one
    /// equal to a level's length appending to it. A level this value alone
    /// holds changes in place, and a shared one is copied first, as
    /// `TclLsetFlat` does. `path` comes from
    /// [`lset_path`](tcl_cmd_core::list::lset_path), which has read each level.
    pub(crate) fn set_list_element(&mut self, path: &[usize], value: Self) {
        let mut level = self;
        for &at in path {
            let items = level.own_list();
            if at == items.len() {
                items.push(Self::list(Vec::new()));
            }
            level = &mut items[at];
        }
        *level = value;
    }

    /// The elements of a list, to be changed: the value is this handle's own
    /// and has no string any more.
    fn own_list(&mut self) -> &mut Vec<Self> {
        let held = self.list_rep().unwrap_or_default();
        if Rc::get_mut(&mut self.0).is_none() {
            *self = Self::list(held.to_vec());
        }
        drop(held);
        let obj = Rc::get_mut(&mut self.0).expect("the value is this handle's own");
        *obj.string.get_mut() = None;
        obj.measure.set(UNMEASURED);
        obj.string_typed.set(false);
        let intrep = obj.intrep.get_mut();
        if let IntRep::ParsedList(held) = intrep {
            *intrep = IntRep::List(std::mem::take(held));
        }
        let IntRep::List(held) = intrep else {
            unreachable!("the value was read as a list");
        };
        Rc::make_mut(held)
    }

    fn list_rep(&self) -> Result<Rc<Vec<Value>>, TclError> {
        if let Some(items) = self.held_elements()
            && (!self.is_string_typed() || are_plain_strings(&items))
        {
            return Ok(items);
        }
        // A dictionary read from a string is parsed again: its repeated keys
        // are elements of the list.
        let dict = match &*self.0.intrep.borrow() {
            IntRep::Dict(dict) if self.0.string.borrow().is_none() => Some(Rc::clone(dict)),
            _ => None,
        };
        if let Some(dict) = dict {
            let items = Rc::new(
                dict.pairs
                    .iter()
                    .flat_map(|(key, value)| [key.clone(), value.clone()])
                    .collect(),
            );
            *self.0.intrep.borrow_mut() = IntRep::List(Rc::clone(&items));
            return Ok(items);
        }
        let text = self.to_text();
        let elems =
            list::split_value_list(text.as_bytes(), tcl_syntax::backslash::runtime_escapes())
                .map_err(|e| {
                    TclError::with_error_code(e.full_message(&text.to_unicode()), e.error_code())
                })?;
        let items = Rc::new(
            elems
                .into_iter()
                .map(|bytes| Self::text(TclText::from_bytes(bytes)))
                .collect(),
        );
        *self.0.intrep.borrow_mut() = IntRep::ParsedList(Rc::clone(&items));
        Ok(items)
    }

    /// Whether the value is a canonical list (`TclListObjIsCanonical`): a
    /// list with no string, or one generated from the list. A script that is
    /// one runs as one command whose words are its elements, without being
    /// compiled (`TclEvalObjEx`'s canonical-list path).
    #[must_use]
    pub fn is_canonical_list(&self) -> bool {
        matches!(&*self.0.intrep.borrow(), IntRep::List(_))
    }

    /// The canonical list a compiler built from literal words, spelt
    /// `canonical` (C's `TclCompileListCmd` list literal). A spelling that is
    /// not a list stays a string.
    pub(crate) fn list_literal(canonical: &str) -> Self {
        match list::split_list(canonical) {
            Ok(elems) => Self::from_parts(
                None,
                IntRep::List(Rc::new(
                    elems.iter().map(|c| Value::string(c.as_ref())).collect(),
                )),
            ),
            Err(_) => Self::string(canonical),
        }
    }

    /// Compile the value as a script whatever it holds, as `INST_EVAL_STK`
    /// does: the bytecode replaces a list rep, so a canonical list is no longer
    /// one and a later evaluation of the same value compiles it too.
    pub(crate) fn compile_as_script(&self) {
        self.forget_list_rep();
    }

    /// The string as C's character-indexed reads take it (`Tcl_GetCharLength`,
    /// `Tcl_GetUnicodeFromObj`), which convert the value to a string: a
    /// canonical list is no longer one, so a later evaluation compiles it, and
    /// a number reads as its printed digits from then on. A pure byte array is
    /// read as its bytes and stays one.
    pub(crate) fn to_char_str(&self) -> Rc<str> {
        self.to_string_type().to_unicode()
    }

    pub(crate) fn to_char_text(&self) -> TclText {
        match self.pure_bytes() {
            Some(bytes) => bytes_text(&bytes),
            None => self.to_string_type(),
        }
    }

    /// The text `Tcl_GetCharLength` counts: it answers a string shorter than
    /// two bytes without converting the value.
    pub(crate) fn to_counted_text(&self) -> TclText {
        let short = self.0.string.borrow().clone();
        match short.filter(|text| text.as_bytes().len() < 2) {
            Some(text) => text,
            None => self.to_char_text(),
        }
    }

    /// Convert the value to C's string type, whatever it holds.
    pub(crate) fn to_string_type(&self) -> TclText {
        let text = self.to_text();
        match self.held_elements() {
            // What the string would be parsed to again.
            Some(items) if self.0.string.borrow().is_some() && are_plain_strings(&items) => {
                *self.0.intrep.borrow_mut() = IntRep::ParsedList(items);
            }
            _ => self.forget_list_rep(),
        }
        if !self.0.string_typed.replace(true) {
            self.forget_number_digits(&text);
            if self.held_bytes().is_some() {
                *self.0.intrep.borrow_mut() = IntRep::Str;
            }
        }
        text
    }

    /// Keep what the digits a number printed to read back as
    /// ([`number::double_read_back`], [`number::wide_reads_back`]), as C's
    /// next numeric read parses them once a character read has converted it to
    /// a string.
    fn forget_number_digits(&self, printed: &TclText) {
        if self.held_int().is_some_and(|n| !number::wide_reads_back(n)) {
            *self.0.intrep.borrow_mut() = IntRep::Str;
            return;
        }
        let Some(f) = self.double_rep() else {
            return;
        };
        let intrep = match number::double_read_back(f, printed.as_bytes()) {
            Some(DoubleReadBack::Double(read)) => IntRep::Double(read),
            Some(DoubleReadBack::Text) => IntRep::Str,
            None => return,
        };
        *self.0.intrep.borrow_mut() = intrep;
    }

    /// The string of a value read as a regular expression, which C converts
    /// to its compiled regexp type (`Tcl_GetRegExpFromObj`): a canonical list
    /// is no longer one, nor is the value a string.
    pub(crate) fn to_pattern_str(&self) -> Rc<str> {
        self.forget_list_rep();
        self.0.string_typed.set(false);
        self.to_str()
    }

    /// Whether C holds the value as its string type ([`Obj::string_typed`]),
    /// which `INST_STR_MATCH` asks of either operand before it reads both by
    /// character.
    pub(crate) fn is_string_typed(&self) -> bool {
        self.0.string_typed.get()
    }

    /// Whether C holds the value with no type or as a string, which
    /// `TclStringMatchObj` asks of the string before it reads both operands
    /// by character.
    pub(crate) fn is_untyped_or_string(&self) -> bool {
        self.is_string_typed()
            || matches!(&*self.0.intrep.borrow(), IntRep::Str | IntRep::Growing(_))
    }

    /// Replace a list representation after a string, regexp or script read.
    fn forget_list_rep(&self) {
        let Some(items) = self.held_elements() else {
            return;
        };
        let _ = self.to_text();
        let mut intrep = self.0.intrep.borrow_mut();
        *intrep = if self.0.string.borrow().is_some() {
            IntRep::Str
        } else {
            // Keep the elements if rendering hit the depth limit and could
            // not cache a complete string.
            IntRep::ParsedList(items)
        };
    }

    /// The byte length this value has, or would have once rendered, counting
    /// no further than just past `cap`: a string's bytes, a number's digits,
    /// and a list's or dict's elements plus a separator between each (the
    /// quoting rendering may add is not counted). A list is measured through
    /// its elements rather than rendered — a list holding itself twice, nested
    /// a few dozen deep, renders to more than any host has — and a complete
    /// measure is kept, so a list built from measured elements costs one pass.
    pub(crate) fn measured_bytes(&self, cap: u64) -> u64 {
        self.measured_bytes_at_depth(cap, 0)
    }

    /// [`Value::measured_bytes`] at nesting `depth`; past the depth
    /// [`Value::to_str`] renders, an element counts as one byte.
    fn measured_bytes_at_depth(&self, cap: u64, depth: u32) -> u64 {
        if let Some(s) = self.0.string.borrow().as_ref() {
            return s.as_bytes().len() as u64;
        }
        let cached = self.0.measure.get();
        if cached != UNMEASURED {
            return cached;
        }
        let total = match &*self.0.intrep.borrow() {
            IntRep::Str | IntRep::Path(_) => return 0,
            IntRep::Growing(text) => return text.len() as u64,
            IntRep::Bytes(bytes) => bytes_text(bytes).as_bytes().len() as u64,
            IntRep::Bool(_) => return 1,
            IntRep::Int(i64::MIN) => number::print_wide(i64::MIN).len() as u64,
            IntRep::Int(n) => {
                u64::from(n.unsigned_abs().checked_ilog10().unwrap_or(0) + 1) + u64::from(*n < 0)
            }
            IntRep::Double(f) => number::print_double(*f).len() as u64,
            _ if MAX_LIST_TO_STR_DEPTH.exceeded(depth) => return 1,
            IntRep::List(items) | IntRep::ParsedList(items) => {
                measure_elements(items.iter(), cap, depth)
            }
            IntRep::Dict(dict) => measure_elements(
                dict.pairs.iter().flat_map(|(key, value)| [key, value]),
                cap,
                depth,
            ),
        };
        if total > cap {
            return total;
        }
        self.0.measure.set(total);
        total
    }

    /// How many handles this object has.
    pub(crate) fn handles(&self) -> usize {
        Rc::strong_count(&self.0)
    }

    /// Whether two handles refer to the same Tcl value object.
    #[must_use]
    pub(crate) fn is_same_object(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Where the object is, without a handle that would make it shared.
    #[cfg(test)]
    pub(crate) fn address(&self) -> usize {
        Rc::as_ptr(&self.0).addr()
    }

    pub(crate) fn normalised_path(&self) -> Option<Rc<NormalisedPath>> {
        match &*self.0.intrep.borrow() {
            IntRep::Path(path) => Some(Rc::clone(path)),
            _ => None,
        }
    }

    pub(crate) fn set_normalised_path(&self, path: NormalisedPath) {
        let _ = self.to_text();
        *self.0.intrep.borrow_mut() = IntRep::Path(Rc::new(path));
        self.0.string_typed.set(false);
    }

    /// `tcl::unsupported::representation` of this value under `release`: its
    /// rep as C names the type, its handle count and its address. A boolean
    /// read from a word (`yes`) is C's `boolean` (`booleanString` before 9.0);
    /// one a comparison made is C's `int`.
    pub(crate) fn representation(&self, release: tcl_dialect::TclVersion) -> String {
        use tcl_cmd_core::representation::{Internal, Representation, describe};
        if matches!(&*self.0.intrep.borrow(), IntRep::Growing(_)) {
            let _ = self.to_text();
        }
        let string = self.0.string.borrow().clone();
        let address = |p: *const ()| p as usize;
        let (type_name, internal) = match &*self.0.intrep.borrow() {
            _ if self.is_string_typed() => (
                Some("string"),
                Internal::Words(address(Rc::as_ptr(&self.0).cast()), 0),
            ),
            IntRep::Bytes(bytes) => (
                Some("bytearray"),
                Internal::Words(address(Rc::as_ptr(bytes).cast()), 0),
            ),
            IntRep::Str | IntRep::Growing(_) => (None, Internal::None),
            IntRep::Path(path) => (
                Some("path"),
                Internal::Words(address(Rc::as_ptr(path.bytes()).cast()), 0),
            ),
            IntRep::Int(n) => (Some("int"), Internal::Bits(n.cast_unsigned())),
            IntRep::Double(x) => (Some("double"), Internal::Double(*x)),
            IntRep::Bool(b) => {
                let word = string
                    .as_ref()
                    .is_some_and(|s| !matches!(s.as_bytes(), b"0" | b"1"));
                let name = match (word, release >= tcl_dialect::TclVersion::V9_0) {
                    (false, _) => "int",
                    (true, true) => "boolean",
                    (true, false) => "booleanString",
                };
                (Some(name), Internal::Words(usize::from(*b), 0))
            }
            IntRep::List(items) | IntRep::ParsedList(items) => (
                Some("list"),
                Internal::Words(address(Rc::as_ptr(items).cast()), 0),
            ),
            IntRep::Dict(rep) => (
                Some("dict"),
                Internal::Words(address(Rc::as_ptr(rep).cast()), 0),
            ),
        };
        let text = describe(
            &Representation {
                type_name,
                ref_count: Rc::strong_count(&self.0),
                address: address(Rc::as_ptr(&self.0).cast()),
                internal,
                string: string.as_ref().map(TclText::as_bytes),
            },
            release,
        );
        TclText::from_bytes(text).to_unicode().to_string()
    }
}

/// A byte array's string, one character a byte.
fn bytes_text(bytes: &[u8]) -> TclText {
    TclText::from_codepoints(bytes.iter().copied().map(u32::from))
}

/// The bytes `items` measure to with a separator between each, stopping once
/// past `cap`.
fn measure_elements<'a>(items: impl Iterator<Item = &'a Value>, cap: u64, depth: u32) -> u64 {
    let mut total = 0u64;
    for (i, item) in items.enumerate() {
        total = total
            .saturating_add(u64::from(i > 0))
            .saturating_add(item.measured_bytes_at_depth(cap.saturating_sub(total), depth + 1));
        if total > cap {
            break;
        }
    }
    total
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Value({:?})", &*self.to_str())
    }
}

/// How the emulated release evaluates the script `words` make, one word as
/// it is or several joined by `Tcl_ConcatObj`: `TclEvalObjEx` runs a canonical
/// list as one command whose words are its elements, without compiling it,
/// and compiles anything else. `Tcl_ConcatObj` keeps canonical lists and empty
/// words a canonical list, but for a later list whose first element starts a
/// comment.
/// The words `TclEvalObjEx` runs a script of `words` as where it evaluates
/// it directly ([`script_evaluation`]): the elements of its canonical lists,
/// the very values the lists hold, in order.
pub(crate) fn direct_script_words(words: &[Value]) -> Option<Vec<Value>> {
    if script_evaluation(words) != CommandEvaluation::Direct {
        return None;
    }
    let mut out = Vec::new();
    for word in words.iter().filter(|word| word.is_canonical_list()) {
        out.extend(word.as_list().ok()?.iter().cloned());
    }
    Some(out)
}

pub(crate) fn script_evaluation(words: &[Value]) -> CommandEvaluation {
    let mut started = false;
    for word in words {
        if word.is_canonical_list() {
            let comment = word
                .as_list()
                .ok()
                .and_then(|items| items.first().map(|first| first.to_str().starts_with('#')))
                .unwrap_or(false);
            if started && comment {
                return CommandEvaluation::Compiled;
            }
            started = true;
        } else if words.len() == 1 || !word.to_str().is_empty() {
            return CommandEvaluation::Compiled;
        }
    }
    if started {
        CommandEvaluation::Direct
    } else {
        CommandEvaluation::Compiled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TclEvalObjEx` runs a canonical list without compiling it, and
    /// `Tcl_ConcatObj` keeps canonical lists and empty words one; tclsh 8.6.18
    /// shows it with `eval [list string range $s 0 end-2147483649]` and
    /// `eval [list string range] [list $s 0 end-2147483649]` ranging nothing,
    /// where the string spelling of either, and a mix of a list and a string,
    /// range the whole string.
    #[test]
    fn a_canonical_list_script_is_evaluated_directly() {
        use CommandEvaluation::{Compiled, Direct};
        let list = || Value::list(vec![Value::string("string"), Value::string("range")]);
        assert_eq!(script_evaluation(&[list()]), Direct);
        assert_eq!(script_evaluation(&[list(), Value::empty(), list()]), Direct);
        let rendered = list();
        assert_eq!(&*rendered.to_str(), "string range");
        assert_eq!(script_evaluation(&[rendered]), Direct);
        let parsed = Value::string("string range");
        assert_eq!(parsed.as_list().map(|items| items.len()).ok(), Some(2));
        assert_eq!(script_evaluation(&[parsed]), Compiled);
        assert_eq!(script_evaluation(&[list(), Value::string("a b")]), Compiled);
        assert_eq!(script_evaluation(&[Value::empty()]), Compiled);
        let comment = Value::list(vec![Value::string("#c")]);
        assert_eq!(script_evaluation(&[list(), comment]), Compiled);
    }

    #[test]
    fn a_string_read_keeps_the_elements_a_parse_would_give() {
        let same = |list: &Value, items: &Rc<Vec<Value>>| {
            Rc::ptr_eq(&list.as_list().expect("a list"), items)
        };
        let list = Value::list(vec![Value::string("a"), Value::string("b c")]);
        let items = list.as_list().expect("a list");
        list.to_string_type();
        assert!(list.existing_list().is_none());
        assert!(same(&list, &items));

        let numbers = Value::list(vec![Value::string("a"), Value::int(5)]);
        let items = numbers.as_list().expect("a list");
        numbers.to_string_type();
        assert!(!same(&numbers, &items));
    }

    /// `TclCompileListCmd` pushes `[list …]` of literal words as its list
    /// object, and `INST_EVAL_STK` compiling a canonical list leaves it a
    /// string: tclsh 8.6.18 ranges nothing for `eval` of the one and the whole
    /// string for `catch $b; eval $b` in a procedure.
    #[test]
    fn a_list_literal_is_canonical_until_compiled_as_a_script() {
        use CommandEvaluation::{Compiled, Direct};
        let literal = Value::list_literal("string range {a b}");
        assert!(literal.is_canonical_list());
        assert_eq!(&*literal.to_str(), "string range {a b}");
        assert_eq!(literal.as_list().map(|items| items.len()).ok(), Some(3));
        assert_eq!(script_evaluation(std::slice::from_ref(&literal)), Direct);
        literal.compile_as_script();
        assert!(!literal.is_canonical_list());
        assert_eq!(&*literal.to_str(), "string range {a b}");
        assert_eq!(literal.as_list().map(|items| items.len()).ok(), Some(3));
        assert_eq!(script_evaluation(&[literal]), Compiled);
        assert!(!Value::list_literal("a {b").is_canonical_list());
        let parsed = Value::string("a b");
        parsed.compile_as_script();
        assert!(!parsed.is_canonical_list());
    }

    #[test]
    fn int_shimmers_to_string() {
        assert_eq!(&*Value::int(42).to_str(), "42");
        assert_eq!(&*Value::double(2.0).to_str(), "2.0");
        assert_eq!(&*Value::bool(true).to_str(), "1");
        assert_eq!(&*Value::empty().to_str(), "");
    }

    #[test]
    fn string_shimmers_to_int() {
        assert_eq!(Value::string("42").as_int().unwrap(), 42);
        assert_eq!(Value::string("  -7 ").as_int().unwrap(), -7);
        assert!(Value::string("abc").as_int().is_err());
    }

    #[test]
    fn list_roundtrip() {
        let v = Value::list(vec![Value::int(1), Value::string("a b")]);
        assert_eq!(&*v.to_str(), "1 {a b}");
        let parsed = Value::string("1 {a b}").as_list().unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(&*parsed[1].to_str(), "a b");
    }

    #[test]
    fn boolean_words() {
        assert!(Value::string("yes").as_bool().unwrap());
        assert!(!Value::string("off").as_bool().unwrap());
        assert!(Value::string("3").as_bool().unwrap());
    }

    #[test]
    fn boolean_numeric_whitespace_matches_tcl() {
        assert!(Value::string("true").as_bool().unwrap());
        for value in [" true", "true ", "\ttrue\r"] {
            assert!(Value::string(value).as_bool().is_err(), "{value:?}");
        }
        assert!(Value::string("\t42\r").as_bool().unwrap());
        for value in ["\u{2003}42", "42\u{2003}"] {
            assert!(Value::string(value).as_bool().is_err(), "{value:?}");
        }
    }

    /// The boolean-context acceptor, oracle-pinned (tclsh 8.6/9.0): word
    /// prefixes resolve, any number compares against zero, `Inf` is truthy —
    /// and `NaN` is a domain error ("floating point value is Not a Number"),
    /// never a truth value.
    #[test]
    fn boolean_context_matches_oracle() {
        assert!(Value::string("tru").as_bool().unwrap());
        assert!(!Value::string("of").as_bool().unwrap());
        assert!(Value::string("0.5").as_bool().unwrap());
        assert!(!Value::string("0x0").as_bool().unwrap());
        assert!(Value::string("Inf").as_bool().unwrap());
        assert!(Value::string("18446744073709551616").as_bool().unwrap());
        let err = Value::string("NaN").as_bool().unwrap_err();
        assert!(
            err.message.contains("Not a Number"),
            "NaN must be the C domain error, got: {}",
            err.message
        );
        assert!(Value::string("o").as_bool().is_err(), "ambiguous prefix");
    }

    /// `Value::to_str`'s descent into `IntRep::List` children recursing once
    /// per nesting level with no depth cap — a plain `for {set i 0} {$i<N}
    /// {incr i} {set v [list $v]}` loop builds the input, no `{*}` tricks
    /// needed — empirically overflows the native stack (SIGABRT) between
    /// depth 1200 and 1250 on a 2 MiB thread (`cargo test`'s per-test
    /// default). 2000 is comfortably past both that crash range and
    /// `MAX_LIST_TO_STR_DEPTH` (256); the assertion is that `to_str` returns
    /// at all, not what it returns.
    ///
    /// Deliberately NOT 50,000+: constructing (and, at the end of this
    /// test, dropping) a `Value::list` chain nested that deep is its own,
    /// unrelated native-stack risk — `Value` has no custom `Drop` impl, so
    /// the compiler-generated recursive drop glue walks the same chain a
    /// naive `to_str` would (empirically, SIGABRT between depth 3500 and 4000
    /// on a 2 MiB thread for construction+drop alone, independent of
    /// `to_str` or any other operation). That is a separate, genuinely
    /// unbounded-depth concern in `Value`'s representation itself, and this
    /// test does not cover it.
    #[test]
    fn deeply_nested_list_to_str_survives() {
        const DEPTH: usize = 2_000;
        let mut v = Value::string("leaf");
        for _ in 0..DEPTH {
            v = Value::list(vec![v]);
        }
        let s = v.to_str();
        assert!(!s.is_empty());
    }

    /// A moderately nested `[list $v]` chain (well under
    /// `MAX_LIST_TO_STR_DEPTH`) is byte-for-byte unaffected by the depth
    /// cap: its output matches an independent oracle (hand-driving
    /// `list::join_list` the same number of times, entirely outside
    /// `Value`) exactly.
    #[test]
    fn moderately_nested_list_to_str_matches_naive_join() {
        const DEPTH: usize = 20;
        let mut v = Value::string("a b");
        let mut expected = "a b".to_string();
        for _ in 0..DEPTH {
            v = Value::list(vec![v]);
            expected = list::join_list(std::iter::once(expected.as_str()));
        }
        assert_eq!(&*v.to_str(), expected.as_str());
    }

    /// The depth-cap fallback must not poison the shared string cache: a
    /// value that only exceeds `MAX_LIST_TO_STR_DEPTH` because of *where*
    /// it happens to be nested inside a deeper structure (reached via a
    /// shared `Rc<Obj>`, e.g. the same sublist embedded in two different
    /// places) must still render its true value when addressed directly
    /// afterwards, starting fresh at depth 0 — not a cached placeholder
    /// left over from the capped render.
    #[test]
    fn depth_cap_fallback_does_not_poison_the_shared_string_cache() {
        // `chain`: 10 levels of `[list $v]` around a value that needs
        // brace-quoting ("a b"), well within the cap on its own.
        let mut chain = Value::string("a b");
        let mut expected = "a b".to_string();
        for _ in 0..10 {
            chain = Value::list(vec![chain]);
            expected = list::join_list(std::iter::once(expected.as_str()));
        }
        // `far_outer`: the *same* `chain` object (`Rc` clone), wrapped 300
        // more levels deep — deep enough that reaching `chain` from here
        // exceeds `MAX_LIST_TO_STR_DEPTH` (256), even though `chain` itself
        // is shallow.
        let mut far_outer = chain.clone();
        for _ in 0..300 {
            far_outer = Value::list(vec![far_outer]);
        }
        // Force the deep, capped render first: `chain`'s own `Obj` must come
        // out of this untouched (not cached with the placeholder).
        let far_str = far_outer.to_str();
        assert!(
            far_str.contains(TOO_DEEPLY_NESTED_PLACEHOLDER),
            "expected the placeholder somewhere in: {far_str}"
        );
        // A fresh call directly on the same shared value, starting back at
        // depth 0, must render its true (well-within-cap) value — not the
        // placeholder that would have leaked in had the capped render above
        // wrongly cached it.
        assert_eq!(&*chain.to_str(), expected.as_str());
    }
}
