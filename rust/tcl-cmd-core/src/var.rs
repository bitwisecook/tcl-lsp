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

//! Variable-mutating command cores — the *compute the new value* half of
//! `append`/`lappend`, shared over [`ValueOps`].
//!
//! These return the value to store; the caller (a thin per-runtime adapter)
//! owns the **store** (a single `set`, which fires the write trace) plus the
//! command-specific edges that differ across runtimes and can't live here: the
//! const-variable check, the array-element split, and the no-argument forms
//! (`append x` reads, erroring if unset; `lappend x` reads, creating an empty
//! list if unset). Keeping the store in the adapter means the write trace fires
//! exactly once over the whole operation — the common, user-visible case —
//! while the in-place growth below keeps a building loop amortised O(1) per byte
//! instead of O(n²).
//!
//! Both halves are **byte-exact**: `append` works over [`ValueOps::as_bytes`]/
//! [`ValueOps::new_bytes`], not the lossy char seam, so `append data $binary`
//! preserves bytes > 127; `lappend` works over list *element values*, which are
//! never stringified, so it is byte-exact for free.

use tcl_dialect::TclVersion;
use tcl_syntax::text::TclText;
use tcl_syntax::value::ValueOps;

use crate::error::{CmdError, VarMiss, VarOp};

/// The base cell selected by variable storage before a miss is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarShape {
    /// The name has no binding.
    Missing,
    /// The name selected an attached cell without a value.
    Undefined,
    /// The cell holds a scalar.
    Scalar,
    /// The cell holds an array.
    Array,
}

/// Classify a failed access from the already selected cell. For an element
/// access, `element_found` says whether the element had an attached cell.
#[must_use]
pub const fn classify_miss(op: VarOp, shape: VarShape, element_found: Option<bool>) -> VarMiss {
    match (shape, element_found) {
        (VarShape::Array, Some(true)) => VarMiss::UndefinedElement,
        (VarShape::Array, Some(false)) => VarMiss::NoSuchElement,
        (VarShape::Scalar, Some(_)) => VarMiss::NotArray,
        (VarShape::Array, None) if !matches!(op, VarOp::Unset) => VarMiss::IsArray,
        (VarShape::Undefined | VarShape::Array | VarShape::Scalar, None) => VarMiss::Undefined,
        _ => VarMiss::NoSuchVariable,
    }
}

/// `append`'s new value: `cur` (the variable's current value, or `None` if it
/// was unset → empty) with every `values` element's bytes appended. Grows `cur`
/// in place when the runtime can (returning the same value), else builds a fresh
/// one. Byte-exact. Never fails (byte concatenation always succeeds).
///
/// `values` is assumed non-empty — the no-argument `append x` form is a read,
/// handled by the adapter.
///
/// As C's `TclPtrSetVarIdx` and `Tcl_AppendObjToObj`, an unset variable takes
/// the first value itself and an empty value appends nothing, so where nothing
/// else is appended the variable holds that same value (a list stays the list
/// it was).
pub fn append_bytes<O, V>(ops: &mut O, cur: Option<V>, values: &[V]) -> V
where
    O: ValueOps<Value = V>,
    V: Clone,
{
    let appends =
        |ops: &mut O, values: &[V]| values.iter().any(|val| !ops.as_bytes(val).is_empty());
    let Some(mut v) = cur else {
        if let Some((first, rest)) = values.split_first()
            && !appends(ops, rest)
        {
            return first.clone();
        }
        // Unset variable: build a fresh value from the appended bytes.
        let mut buf = Vec::new();
        for val in values {
            buf.extend_from_slice(&ops.as_bytes(val));
        }
        return ops.new_bytes(&buf);
    };
    if !appends(ops, values) {
        return v;
    }
    // Grow `v` in place for as many leading values as the runtime allows. The
    // capability is all-or-nothing in practice (it depends on `v`'s shared/typed
    // state, which appending doesn't change), but the loop tolerates a partial
    // prefix and rebuilds from `v`'s current bytes for the remainder.
    let mut grew = 0;
    for val in values {
        let bytes = ops.as_bytes(val);
        if ops.try_append_bytes_in_place(&mut v, &bytes) {
            grew += 1;
        } else {
            break;
        }
    }
    if grew == values.len() {
        return v;
    }
    let mut buf = ops.as_bytes(&v).to_vec();
    for val in &values[grew..] {
        buf.extend_from_slice(&ops.as_bytes(val));
    }
    if TclText::is_text(&buf) {
        ops.new_characters(TclText::from_bytes(buf))
    } else {
        ops.new_bytes(&buf)
    }
}

/// `lappend`'s new value: `cur` (or `None` → an empty list) with every `values`
/// element appended as a list element. Grows `cur` in place when the runtime can
/// (returning the same value), else builds a fresh list. Byte-exact (elements
/// are never stringified). Errors with the canonical list-parse message if `cur`
/// is not a well-formed list.
///
/// `values` is assumed non-empty — the no-argument `lappend x` form (read, or
/// create-empty-if-unset) is handled by the adapter.
pub fn lappend_value<O, V>(ops: &mut O, cur: Option<V>, values: &[V]) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
    V: Clone,
{
    let Some(mut v) = cur else {
        return Ok(ops.new_list(values.to_vec()));
    };
    let mut grew = 0;
    for val in values {
        if ops.try_list_append_in_place(&mut v, val) {
            grew += 1;
        } else {
            break;
        }
    }
    if grew == values.len() {
        return Ok(v);
    }
    // Rebuild from `v`'s elements (which validates it as a list) + the rest.
    let mut items = ops.list_elements(&v)?;
    items.extend(values[grew..].iter().cloned());
    Ok(ops.new_list(items))
}

/// How a loop command reports that it could not store into a loop variable.
#[derive(Debug, PartialEq, Eq)]
pub enum LoopStoreFailure {
    /// The command's own message instead of the store's.
    Replaced(String),
    /// The store's error, with this frame added to `errorInfo`.
    Traced(String),
    /// The store's error as it is.
    Plain,
}

/// The report of `command` (`foreach`, `lmap`, `dict for`, `dict map` or
/// `dict filter`) for its variable `name`, the `position`th of its group. A
/// loop the release `compiled` stores as `set` does.
#[must_use]
pub fn loop_store_failure(
    command: &str,
    position: usize,
    name: &str,
    release: TclVersion,
    compiled: bool,
) -> LoopStoreFailure {
    let half = if position == 0 { "key" } else { "value" };
    match command {
        _ if compiled => LoopStoreFailure::Plain,
        "foreach" if release < TclVersion::V8_5 => {
            LoopStoreFailure::Replaced(format!("couldn't set loop variable: \"{name}\""))
        }
        "foreach" | "lmap" => {
            LoopStoreFailure::Traced(format!("setting {command} loop variable \"{name}\""))
        }
        "dict for" | "dict filter" if release < TclVersion::V8_6 => {
            LoopStoreFailure::Replaced(format!("couldn't set {half} variable: \"{name}\""))
        }
        "dict filter" => {
            LoopStoreFailure::Traced(format!("\"dict filter\" filter script {half} variable"))
        }
        _ => LoopStoreFailure::Plain,
    }
}

/// `catch`'s own message when it cannot store into its result (`position` 0)
/// or options variable, up to 8.5.
#[must_use]
pub fn catch_store_failure(position: usize, release: TclVersion) -> Option<&'static str> {
    (release < TclVersion::V8_6).then_some(if position == 0 {
        "couldn't save command result in variable"
    } else {
        "couldn't save return options in variable"
    })
}

#[cfg(test)]
mod tests {
    use super::{LoopStoreFailure, catch_store_failure, loop_store_failure};
    use tcl_dialect::TclVersion;

    #[test]
    fn a_failed_store_is_reported_as_the_release_does() {
        assert_eq!(
            loop_store_failure("foreach", 0, "y(c)", TclVersion::V8_4, false),
            LoopStoreFailure::Replaced("couldn't set loop variable: \"y(c)\"".into())
        );
        assert_eq!(
            loop_store_failure("dict for", 1, "v", TclVersion::V8_5, false),
            LoopStoreFailure::Replaced("couldn't set value variable: \"v\"".into())
        );
        assert_eq!(
            loop_store_failure("dict for", 1, "v", TclVersion::V8_6, false),
            LoopStoreFailure::Plain
        );
        assert!(catch_store_failure(1, TclVersion::V8_5).is_some());
        assert!(catch_store_failure(1, TclVersion::V8_6).is_none());
    }
}
