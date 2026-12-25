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

//! Original-object append operations, shared by the concrete object backends.

use std::rc::Rc;

use tcl_syntax::native_object::{NativeObjectCacheSnapshot as Cache, NativeObjectSnapshot};
use tcl_syntax::native_object_append::{
    NativeObjectAppendAction as Action, NativeObjectAppendProtocol,
};
use tcl_syntax::native_string::{NativeStringProtocol, NativeStringStorageIdentity as Storage};
use tcl_syntax::native_tcl_utf::NativeTclUtf;
use tcl_syntax::raw_string::RawString;
use tcl_syntax::value::ValueError;

/// Concrete physical operations. Recipes supply behavior, never engine authority.
pub trait NativeAppendObjects {
    /// A retained physical object handle.
    type Value: Clone;
    /// Inspect without generating a string or replacing the primary cache.
    fn snapshot(&self, value: &Self::Value) -> Result<NativeObjectSnapshot, ValueError>;
    /// Apply COW using the original receiver's sharing, before retaining a working handle.
    fn prepare_receiver(&self, value: &Self::Value, protocol: NativeStringProtocol) -> Self::Value;
    /// Apply the same COW decision under the actual caller's entered guard.
    /// Neutral implementations keep their existing preparation worker.
    ///
    /// # Errors
    /// Preserves original stage refusal before working receiver adoption.
    fn prepare_receiver_checked(
        &self,
        value: &Self::Value,
        protocol: NativeStringProtocol,
        check: &mut impl FnMut() -> Result<(), ValueError>,
    ) -> Result<Self::Value, ValueError> {
        check()?;
        let prepared = self.prepare_receiver(value, protocol);
        check()?;
        Ok(prepared)
    }

    /// Retain the reached original failure before a working receiver is retired.
    /// Neutral adapters have no entered operation and keep an empty projection.
    fn retain_append_failure(&self, _first: &ValueError) {}

    /// Duplicate source representations into the prepared receiver, preserving its identity.
    fn duplicate_into(&self, receiver: &Self::Value, source: &Self::Value);
    /// Checked duplication into an independently created private receiver.
    /// Physical adapters use their canonical before-admission retirement worker.
    /// Neutral adapters have no callback/cache admission authority of their own.
    fn duplicate_into_checked(
        &self,
        receiver: &Self::Value,
        source: &Self::Value,
        check: &mut impl FnMut() -> Result<(), ValueError>,
    ) -> Result<(), ValueError> {
        check()?;
        self.duplicate_into(receiver, source);
        check()
    }
    /// Reach the original object's selected string updater.
    fn string(
        &self,
        value: &Self::Value,
        protocol: NativeStringProtocol,
    ) -> Result<Rc<[u8]>, ValueError>;
    /// Reach C Unicode storage on the original object.
    fn unicode(
        &self,
        value: &Self::Value,
        protocol: NativeStringProtocol,
    ) -> Result<Rc<[u32]>, ValueError>;
    /// Decode bytes through the selected original Unicode storage producer.
    /// Neutral adapters keep the public-unit recipe; physical adapters supply
    /// their own independently issued plain-char promotion for legacy storage.
    fn decode_unicode_source(
        &self,
        protocol: NativeStringProtocol,
        bytes: &[u8],
    ) -> Result<Rc<[u32]>, ValueError> {
        let version = protocol
            .tcl_version()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "C Unicode source units",
            ))?;
        Ok(Rc::from(
            NativeTclUtf::for_version(version).decode_units(bytes),
        ))
    }
    /// Replace the primary String cache, retaining supplied original resident bytes and storage.
    fn set_string(
        &self,
        value: &Self::Value,
        protocol: NativeStringProtocol,
        resident: Option<(Rc<[u8]>, Storage)>,
        count: Option<usize>,
        unicode: Option<Rc<[u32]>>,
    ) -> Result<(), ValueError>;
    /// Replace the receiver with proper binary backing and no string representation.
    fn set_binary(
        &self,
        value: &Self::Value,
        protocol: NativeStringProtocol,
        bytes: Rc<[u8]>,
    ) -> Result<(), ValueError>;
    /// Create a native string constructor result.
    fn new_string(&self, bytes: Rc<[u8]>) -> Self::Value;
}

fn resident(snapshot: &NativeObjectSnapshot) -> Option<(Rc<[u8]>, Storage)> {
    snapshot
        .resident
        .clone()
        .map(|bytes| (bytes, snapshot.storage.unwrap_or(Storage::Unknown)))
}

/// Working receiver returned by the physical append owner. Its recipe and
/// continuation permission cannot be supplied independently by a consumer.
pub struct PreparedAppendValue<V> {
    value: V,
    protocol: NativeObjectAppendProtocol,
}

impl<V> PreparedAppendValue<V> {
    /// Inspect the working handle without acquiring another ownership reference.
    #[must_use]
    pub const fn value(&self) -> &V {
        &self.value
    }
    /// Transfer the working receiver to the selected publication boundary.
    #[must_use]
    pub fn into_value(self) -> V {
        self.value
    }
}

/// Start an original-object append and retain its prepared ownership receipt.
///
/// # Errors
/// Preserves the reached physical operation's typed storage refusal.
pub fn append_object<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: Option<&O::Value>,
    source: &O::Value,
) -> Result<PreparedAppendValue<O::Value>, ValueError> {
    append_object_inner(ops, protocol, receiver, source, true, false)
        .map(|value| PreparedAppendValue { value, protocol })
}

/// Append one original operand to an independently created private receiver.
/// Its caller retains the actual fresh-result cleanup role. Adapter handle
/// clones must retain allocation safety only: no copy-on-write or native +1
/// occurs around source getters or selected cache retirement.
///
/// # Errors
/// Reached physical append/storage failure or the caller's original refusal.
pub fn append_private_object_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    source: &O::Value,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    append_object_inner_checked(ops, protocol, Some(receiver), source, false, false, check)?;
    check()
}

/// Append C Unicode units to a privately owned result receiver. This is the
/// native Unicode append purpose: existing Unicode receives units directly;
/// a byte-backed String receives the selected native encoding of those units.
pub fn append_unicode_units<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    units: &[u32],
) -> Result<(), ValueError> {
    append_unicode_units_checked(ops, protocol, receiver, units, &mut || Ok(()))
}

/// Checked sibling of the same native Unicode append owner.
///
/// # Errors
/// Reached storage failure or the original caller's terminal refusal.
pub fn append_unicode_units_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    units: &[u32],
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    check()?;
    let strings = protocol.string_protocol();
    if strings.tcl_version().is_none() {
        return Err(ValueError::CommandProtocolUnavailable("C Unicode append"));
    }
    if units.is_empty() {
        return Ok(());
    }
    let shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
    if let Cache::String {
        protocol: origin,
        unicode: None,
        ..
    } = shape.cache
    {
        if origin != strings {
            return Err(ValueError::CommandProtocolUnavailable(
                "native Unicode append cache origin",
            ));
        }
        let mut bytes =
            checked_append_stage(ops, check, || ops.string(receiver, strings))?.to_vec();
        bytes.extend_from_slice(
            &NativeTclUtf::for_version(strings.tcl_version().expect("C append"))
                .encode_string(units)
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "native Unicode append unit width",
                ))?,
        );
        return checked_append_stage(ops, check, || {
            ops.set_string(
                receiver,
                strings,
                Some((Rc::from(bytes), Storage::Allocated)),
                None,
                None,
            )
        });
    }
    let mut unicode = checked_append_stage(ops, check, || ops.unicode(receiver, strings))?.to_vec();
    unicode.extend_from_slice(units);
    let length = unicode.len();
    checked_append_stage(ops, check, || {
        ops.set_string(
            receiver,
            strings,
            None,
            Some(length),
            Some(Rc::from(unicode)),
        )
    })
}

/// Append counted bytes through C's `Tcl_AppendToObj` String/Unicode path.
/// This purpose does not apply `Tcl_AppendObjToObj` binary or empty-object shortcuts.
/// The receiver is borrowed until its actual copy-on-write decision is made.
///
/// # Errors
/// Refuses a non-C issuer or an unavailable original receiver string updater.
pub fn append_counted_bytes<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    bytes: &[u8],
) -> Result<O::Value, ValueError> {
    append_counted_bytes_checked(ops, protocol, receiver, bytes, &mut || Ok(()))
}

/// Append counted bytes with the caller's original operation check at every
/// reached physical stage. This grants no storage or append purpose of its own.
///
/// # Errors
/// Returns the reached storage failure or the caller's terminal stage refusal.
pub fn append_counted_bytes_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    bytes: &[u8],
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<O::Value, ValueError> {
    check()?;
    if protocol.string_protocol().tcl_version().is_none() {
        return Err(ValueError::CommandProtocolUnavailable(
            "C counted String append",
        ));
    }
    let reached = if bytes.is_empty() && !protocol.converts_empty_counted_receiver() {
        Ok(receiver.clone())
    } else {
        let source = checked_append_stage(ops, check, || Ok(ops.new_string(Rc::from(bytes))))?;
        let appended =
            append_object_inner_checked(ops, protocol, Some(receiver), &source, true, true, check);
        drop(source);
        check()?;
        appended
    };
    check()?;
    reached
}

/// Append an already constructed counted String message onto the genuine
/// cell-owned C receiver after its selected publication/COW stages. This
/// borrows both originals and acquires no protective native reference.
///
/// # Errors
/// Refuses a non-C recipe, a non-String append action, or a reached original
/// getter/storage/currency failure. Publication authority remains with the caller.
pub fn append_published_counted_source_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    source: &O::Value,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    check()?;
    if protocol.string_protocol().tcl_version().is_none() {
        return Err(ValueError::CommandProtocolUnavailable(
            "C published counted append",
        ));
    }
    let source_shape = checked_append_stage(ops, check, || ops.snapshot(source))?;
    let receiver_shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
    let action = protocol
        .action(Some(&receiver_shape), &source_shape)
        .map_err(|_| ValueError::CommandProtocolUnavailable("published counted append shape"))?;
    if action != Action::AppendString {
        return Err(ValueError::CommandProtocolUnavailable(
            "published counted String append action",
        ));
    }
    append_c_string(
        ops,
        protocol,
        receiver,
        source,
        &receiver_shape,
        &source_shape,
        check,
    )?;
    check()
}

/// Append one `CString` operand onto the genuine refcount-zero unshared object
/// already allocated by Jim's key constructor. This does not acquire a working
/// native reference or repeat a copy-on-write decision. The caller retains an
/// allocation lease and checks the original operation at every reached stage.
///
/// # Errors
/// Refuses a non-Jim recipe or a failed original getter/storage/currency stage.
/// This supplies storage only, never command-name or table-slot authority.
pub fn append_unshared_jim_cstring<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    original_bytes: &[u8],
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    append_jim_cstring_checked(ops, protocol, receiver, original_bytes, check)
}

/// Append one `CString` onto the actual already published, unshared Jim result.
/// The caller checks the original result slot, receiver sharing and operation
/// before each reached stage; this borrows the header without a native reference.
/// The independent key-constructor API retains its refcount-zero precondition.
///
/// # Errors
/// Refuses a non-Jim recipe or a reached original storage/currentness failure.
pub fn append_published_unshared_jim_cstring<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    original_bytes: &[u8],
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    append_jim_cstring_checked(ops, protocol, receiver, original_bytes, check)
}

/// Append an original object onto the actual published, unshared Jim result.
/// The caller checks the live result slot, its single native reference and
/// original operation at every reached stage. Both headers remain borrowed;
/// no working reference or copy-on-write decision intervenes.
///
/// # Errors
/// Refuses a non-Jim recipe or a reached original storage/currentness failure.
pub fn append_published_unshared_jim_object_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    source: &O::Value,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    if !protocol.string_protocol().is_jim084() {
        return Err(ValueError::CommandProtocolUnavailable(
            "Jim published original-object append",
        ));
    }
    let shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
    append_jim_string_checked(
        ops,
        protocol.string_protocol(),
        receiver,
        source,
        &shape,
        check,
    )?;
    check()
}

/// Append an original object onto the actual private, unshared Jim receiver.
/// The caller retains its cleanup role and checks the live refcount-zero
/// receiver and original operation at every reached stage. Neither header
/// acquires a working reference or a copy-on-write decision.
///
/// # Errors
/// Refuses a non-Jim recipe or a reached original storage/currentness failure.
pub fn append_unshared_jim_object_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    source: &O::Value,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    if !protocol.string_protocol().is_jim084() {
        return Err(ValueError::CommandProtocolUnavailable(
            "Jim private original-object append",
        ));
    }
    let shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
    append_jim_string_checked(
        ops,
        protocol.string_protocol(),
        receiver,
        source,
        &shape,
        check,
    )?;
    check()
}

fn append_jim_cstring_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    original_bytes: &[u8],
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    if !protocol.string_protocol().is_jim084() {
        return Err(ValueError::CommandProtocolUnavailable(
            "Jim original CString append",
        ));
    }
    check()?;
    let bytes = tcl_core_types::c_string_extent(original_bytes);
    if bytes.is_empty() {
        return Ok(());
    }
    let source = ops.new_string(Rc::from(bytes));
    let shape = ops.snapshot(receiver);
    check()?;
    append_jim_string_checked(
        ops,
        protocol.string_protocol(),
        receiver,
        &source,
        &shape?,
        check,
    )
}

/// Continue the same Jim append batch without repeating its original COW decision.
/// No variable publication, callback, or additional value owner may intervene.
///
/// # Errors
/// Refuses a C publication receipt or an unavailable reached native storage operation.
pub fn append_continuation<O: NativeAppendObjects>(
    ops: &O,
    receiver: &mut PreparedAppendValue<O::Value>,
    source: &O::Value,
) -> Result<(), ValueError> {
    if !receiver.protocol.string_protocol().is_jim084() {
        return Err(ValueError::CommandProtocolUnavailable(
            "native append continuation ownership",
        ));
    }
    receiver.value = append_object_inner(
        ops,
        receiver.protocol,
        Some(&receiver.value),
        source,
        false,
        false,
    )?;
    Ok(())
}

/// Closed member-append batch. Its continuation permission is distinct from
/// a variable append, which publishes and reselects its receiver per operand.
pub struct PreparedDictionaryMemberAppend<V>(PreparedAppendValue<V>);
impl<V> PreparedDictionaryMemberAppend<V> {
    /// Transfer the prepared member to its dictionary publication owner.
    #[must_use]
    pub fn into_value(self) -> V {
        self.0.into_value()
    }
}

/// Prepare one member append with the selected original receiver and source.
///
/// # Errors
/// Preserves reached native storage and materialisation failures.
pub fn append_dictionary_member<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: Option<&O::Value>,
    source: &O::Value,
) -> Result<PreparedDictionaryMemberAppend<O::Value>, ValueError> {
    append_object(ops, protocol, receiver, source).map(PreparedDictionaryMemberAppend)
}

/// Append an already prepared dictionary argument batch into one physical member.
/// The command policy supplies its missing receiver and performs any C9 Cat
/// preprocessing before this door. No member publication intervenes.
///
/// # Errors
/// Preserves reached storage failures and rejects unprepared C9 multi-input use.
pub fn append_dictionary_operands<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: Option<&O::Value>,
    sources: &[O::Value],
) -> Result<O::Value, ValueError> {
    let Some((first, rest)) = sources.split_first() else {
        return match receiver {
            None => Ok(ops.new_string(std::rc::Rc::from(&b""[..]))),
            Some(value) => {
                ops.prepare_receiver_checked(value, protocol.string_protocol(), &mut || Ok(()))
            }
        };
    };
    let mut prepared = append_dictionary_member(ops, protocol, receiver, first)?;
    for source in rest {
        append_dictionary_member_continuation(ops, &mut prepared, source)?;
    }
    Ok(prepared.into_value())
}

/// Continue a pinned Jim or C Tcl 8 member batch without repeating COW.
/// No dictionary publication or callback may intervene. C9 multiple source
/// operands require its independent concatenation operation before this door.
///
/// # Errors
/// Refuses a C9 concatenation purpose or unavailable native storage.
pub fn append_dictionary_member_continuation<O: NativeAppendObjects>(
    ops: &O,
    receiver: &mut PreparedDictionaryMemberAppend<O::Value>,
    source: &O::Value,
) -> Result<(), ValueError> {
    let protocol = receiver.0.protocol.string_protocol();
    if protocol
        .tcl_version()
        .is_some_and(|version| version >= tcl_dialect::TclVersion::V9_0)
    {
        return Err(ValueError::CommandProtocolUnavailable(
            "native dictionary concatenation purpose",
        ));
    }
    receiver.0.value = append_object_inner(
        ops,
        receiver.0.protocol,
        Some(&receiver.0.value),
        source,
        false,
        false,
    )?;
    Ok(())
}

/// Append one operand while preserving native source cache effects and receiver identity.
/// Variable lookup, publication, and write observers belong to the retained-cell owner.
///
/// # Errors
/// Refuses unauthenticated storage or unavailable native updater capabilities.
fn append_object_inner<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: Option<&O::Value>,
    source: &O::Value,
    prepare_receiver: bool,
    counted_bytes: bool,
) -> Result<O::Value, ValueError> {
    append_object_inner_checked(
        ops,
        protocol,
        receiver,
        source,
        prepare_receiver,
        counted_bytes,
        &mut || Ok(()),
    )
}

fn checked_append_stage<O: NativeAppendObjects, T>(
    ops: &O,
    check: &mut impl FnMut() -> Result<(), ValueError>,
    stage: impl FnOnce() -> Result<T, ValueError>,
) -> Result<T, ValueError> {
    check()?;
    let reached = stage();
    if let Err(first) = &reached {
        ops.retain_append_failure(first);
    }
    check()?;
    reached
}

fn append_object_inner_checked<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: Option<&O::Value>,
    source: &O::Value,
    prepare_receiver: bool,
    counted_bytes: bool,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<O::Value, ValueError> {
    let source_shape = checked_append_stage(ops, check, || ops.snapshot(source))?;
    let receiver_shape = receiver
        .map(|value| checked_append_stage(ops, check, || ops.snapshot(value)))
        .transpose()?;
    let action = if counted_bytes {
        Action::AppendString
    } else {
        protocol
            .action(receiver_shape.as_ref(), &source_shape)
            .map_err(|_| ValueError::CommandProtocolUnavailable("native append object shape"))?
    };
    let string_protocol = protocol.string_protocol();
    let Some(original_receiver) = receiver else {
        return match action {
            Action::AdoptSource => Ok(source.clone()),
            Action::NewString => {
                let bytes =
                    checked_append_stage(ops, check, || ops.string(source, string_protocol))?;
                let value =
                    checked_append_stage(ops, check, || Ok(ops.new_string(Rc::clone(&bytes))))?;
                checked_append_stage(ops, check, || {
                    ops.set_string(
                        &value,
                        string_protocol,
                        Some((bytes, Storage::Allocated)),
                        None,
                        None,
                    )
                })?;
                Ok(value)
            }
            _ => unreachable!("missing receiver action"),
        };
    };
    let receiver = if prepare_receiver {
        ops.prepare_receiver_checked(original_receiver, string_protocol, check)?
    } else {
        original_receiver.clone()
    };
    let reached = (|| -> Result<(), ValueError> {
        match action {
            Action::PreserveReceiver => return Ok(()),
            Action::DuplicateSource => {
                ops.duplicate_into_checked(&receiver, source, check)?;
                return Ok(());
            }
            Action::AppendBinary => {
                let mut bytes = match &receiver_shape.as_ref().expect("receiver shape").cache {
                    Cache::ByteArray { bytes, .. } => bytes.to_vec(),
                    _ => Vec::new(),
                };
                let Cache::ByteArray { bytes: source, .. } = &source_shape.cache else {
                    unreachable!("binary source action")
                };
                bytes.extend_from_slice(source);
                checked_append_stage(ops, check, || {
                    ops.set_binary(&receiver, string_protocol, Rc::from(bytes))
                })?;
                return Ok(());
            }
            Action::AppendString => {}
            Action::AdoptSource | Action::NewString => unreachable!("existing receiver action"),
        }
        let receiver_shape = receiver_shape.as_ref().expect("receiver shape");
        if string_protocol.is_jim084() {
            append_jim_string_checked(
                ops,
                string_protocol,
                &receiver,
                source,
                receiver_shape,
                check,
            )?;
        } else {
            append_c_string(
                ops,
                protocol,
                &receiver,
                source,
                receiver_shape,
                &source_shape,
                check,
            )?;
        }
        Ok(())
    })();
    if let Err(first) = &reached {
        ops.retain_append_failure(first);
    }
    reached?;
    Ok(receiver)
}

fn append_jim_string_checked<O: NativeAppendObjects>(
    ops: &O,
    string_protocol: NativeStringProtocol,
    receiver: &O::Value,
    source: &O::Value,
    receiver_shape: &NativeObjectSnapshot,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    // Jim obtains the append operand before converting the receiver.
    let source_bytes = ops.string(source, string_protocol);
    check()?;
    let source_bytes = source_bytes?;
    let receiver_bytes = ops.string(receiver, string_protocol);
    check()?;
    let receiver_bytes = receiver_bytes?;
    let old_count = match &receiver_shape.cache {
        Cache::JimString { num_chars } => *num_chars,
        _ => None,
    };
    let count = old_count.map(|count| {
        count
            + RawString::from_bytes(Rc::clone(&source_bytes))
                .jim084_characters()
                .count()
    });
    let mut bytes = receiver_bytes.to_vec();
    bytes.extend_from_slice(&source_bytes);
    let updated = ops.set_string(
        receiver,
        string_protocol,
        Some((Rc::from(bytes), Storage::Allocated)),
        count,
        None,
    );
    check()?;
    updated
}

/// The genuine receiver and source objects of one C append.
struct AppendOperands<'v, V> {
    receiver: &'v V,
    source: &'v V,
}

fn append_c_unicode_source<O: NativeAppendObjects>(
    ops: &O,
    string_protocol: NativeStringProtocol,
    operands: &AppendOperands<'_, O::Value>,
    source_shape: &NativeObjectSnapshot,
    source_bytes: Option<Rc<[u8]>>,
    old_units: &[u32],
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    let AppendOperands { receiver, source } = *operands;
    let source_units = if matches!(source_shape.cache, Cache::String { .. }) {
        checked_append_stage(ops, check, || ops.unicode(source, string_protocol))?
    } else {
        let bytes = match source_bytes {
            Some(bytes) => bytes,
            None => checked_append_stage(ops, check, || ops.string(source, string_protocol))?,
        };
        checked_append_stage(ops, check, || {
            ops.decode_unicode_source(string_protocol, &bytes)
        })?
    };
    if !source_units.is_empty() {
        let mut units = old_units.to_vec();
        units.extend_from_slice(&source_units);
        let count = units.len();
        checked_append_stage(ops, check, || {
            ops.set_string(
                receiver,
                string_protocol,
                None,
                Some(count),
                Some(Rc::from(units)),
            )
        })?;
    }
    Ok(())
}

fn append_c_string<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    receiver: &O::Value,
    source: &O::Value,
    original_receiver_shape: &NativeObjectSnapshot,
    source_shape: &NativeObjectSnapshot,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    let string_protocol = protocol.string_protocol();
    let version = string_protocol.tcl_version().expect("C append protocol");
    // SetStringFromAny converts the receiver before obtaining the append operand.
    let receiver_bytes = if let Cache::String {
        protocol: origin, ..
    } = &original_receiver_shape.cache
    {
        if *origin != string_protocol {
            return Err(ValueError::CommandProtocolUnavailable(
                "native append String cache origin",
            ));
        }
        None
    } else {
        let bytes = checked_append_stage(ops, check, || ops.string(receiver, string_protocol))?;
        let shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
        checked_append_stage(ops, check, || {
            ops.set_string(receiver, string_protocol, resident(&shape), None, None)
        })?;
        Some(bytes)
    };
    let mut receiver_shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
    // C9 reaches GetString(source) before its continuation-byte boundary test.
    let source_bytes = if version >= tcl_dialect::TclVersion::V9_0 {
        let bytes = checked_append_stage(ops, check, || ops.string(source, string_protocol))?;
        if protocol.forces_unicode_for_source(&bytes) {
            checked_append_stage(ops, check, || ops.unicode(receiver, string_protocol))?;
            receiver_shape = checked_append_stage(ops, check, || ops.snapshot(receiver))?;
        }
        Some(bytes)
    } else {
        None
    };
    if let Cache::String {
        unicode: Some(old_units),
        ..
    } = &receiver_shape.cache
    {
        append_c_unicode_source(
            ops,
            string_protocol,
            &AppendOperands { receiver, source },
            source_shape,
            source_bytes,
            old_units,
            check,
        )?;
        return Ok(());
    }
    append_c_byte_source(
        ops,
        protocol,
        &AppendOperands { receiver, source },
        &receiver_shape,
        receiver_bytes,
        source_bytes,
        check,
    )
}

fn append_c_byte_source<O: NativeAppendObjects>(
    ops: &O,
    protocol: NativeObjectAppendProtocol,
    operands: &AppendOperands<'_, O::Value>,
    receiver_shape: &NativeObjectSnapshot,
    receiver_bytes: Option<Rc<[u8]>>,
    source_bytes: Option<Rc<[u8]>>,
    check: &mut impl FnMut() -> Result<(), ValueError>,
) -> Result<(), ValueError> {
    let AppendOperands { receiver, source } = *operands;
    let string_protocol = protocol.string_protocol();
    let source_bytes = match source_bytes {
        Some(bytes) => bytes,
        None => checked_append_stage(ops, check, || ops.string(source, string_protocol))?,
    };
    if source_bytes.is_empty() {
        return Ok(());
    }
    let receiver_bytes = match receiver_bytes {
        Some(bytes) => bytes,
        None => checked_append_stage(ops, check, || ops.string(receiver, string_protocol))?,
    };
    let source_shape = checked_append_stage(ops, check, || ops.snapshot(source))?;
    let count = match (&receiver_shape.cache, &source_shape.cache) {
        (
            Cache::String {
                num_chars: Some(left),
                ..
            },
            Cache::String {
                protocol: origin,
                num_chars: Some(right),
                ..
            },
        ) if *origin == string_protocol
            && protocol.combines_character_counts(*right, source_bytes.len()) =>
        {
            Some(left + right)
        }
        _ => None,
    };
    let mut bytes = receiver_bytes.to_vec();
    bytes.extend_from_slice(&source_bytes);
    checked_append_stage(ops, check, || {
        ops.set_string(
            receiver,
            string_protocol,
            Some((Rc::from(bytes), Storage::Allocated)),
            count,
            None,
        )
    })?;
    Ok(())
}

/// Retained variable publication. Physical receiver borrowing belongs to the backend.
pub trait NativeAppendVariable {
    /// Command result after publication and reached observers.
    type Value;
    /// Backend completion or typed host refusal.
    type Error;
    /// Append one operand into the retained receiver, without read observers or publication.
    fn append_operand(&mut self, source: &Self::Value) -> Result<(), Self::Error>;
    /// Publish pending contents and run the selected write observers.
    fn publish(&mut self) -> Result<Self::Value, Self::Error>;
}

/// Apply C per-operand publication or Jim's single publication after all operands.
/// Inputs are nonempty; the command's no-operand read remains an explicit separate operation.
///
/// # Errors
/// Stops at the first conversion, store, or reached write-observer failure.
pub fn append_operands<O: NativeAppendVariable>(
    ops: &mut O,
    protocol: NativeObjectAppendProtocol,
    sources: &[O::Value],
) -> Result<O::Value, O::Error> {
    assert!(
        !sources.is_empty(),
        "native append operands require a source"
    );
    if protocol.string_protocol().is_jim084() {
        for source in sources {
            ops.append_operand(source)?;
        }
        return ops.publish();
    }
    let mut result = None;
    for source in sources {
        // Result ownership from the preceding publication must not alter the
        // original receiver's sharing at the next native COW decision.
        drop(result.take());
        ops.append_operand(source)?;
        result = Some(ops.publish()?);
    }
    Ok(result.expect("nonempty native append operands"))
}
