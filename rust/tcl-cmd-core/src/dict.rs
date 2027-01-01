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

//! Portable `dict`-family command logic, generic over [`ValueOps`].
//!
//! The pure dict operations — read/build/describe dict values without touching
//! interpreter variables. Keys are compared by string rep ([`ValueOps::as_str`]),
//! and dicts are canonicalised (last value wins, first-occurrence order) by the
//! [`ValueOps::dict_pairs`] seam. `dict info` also routes through the shared Tcl
//! hash-table owner. The variable-mutating members (`dict set`/
//! `unset`/`incr`/`append`/`lappend`/`for`/`update`/`with`) keep per-runtime
//! adapters that reuse [`upsert`]/[`lookup`] over the same seam.
//!
//! [`ValueOps`]: tcl_syntax::value::ValueOps

use tcl_syntax::glob::utf_case_match_in;
use tcl_syntax::text::TclText;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::namespace::TclStringHashOrder;

/// The variable operand and remaining usage for keyed dict mutations.
#[must_use]
pub fn mutation_usage(release: tcl_dialect::TclVersion, operands: &str) -> String {
    let variable = if release < tcl_dialect::TclVersion::V8_6 {
        "varName"
    } else {
        "dictVarName"
    };
    format!("{variable} {operands}")
}

/// The instruction that stores the variables of a compiled `dict with` or
/// `dict update` back, which `-errorstack` names when that fails.
#[must_use]
pub fn write_back_instruction(subcommand: &str) -> &'static str {
    if subcommand == "with" {
        "dictRecombineImm"
    } else {
        "dictUpdateEnd"
    }
}

/// The usage suffix for a read of a dict value.
#[must_use]
pub fn get_usage(release: tcl_dialect::TclVersion) -> &'static str {
    if release < tcl_dialect::TclVersion::V8_6 {
        "dictionary ?key key ...?"
    } else {
        "dictionary ?key ...?"
    }
}

/// The usage suffix for a dict iteration.
#[must_use]
pub fn for_usage(release: tcl_dialect::TclVersion) -> &'static str {
    if release < tcl_dialect::TclVersion::V8_6 {
        "{keyVar valueVar} dictionary script"
    } else {
        "{keyVarName valueVarName} dictionary script"
    }
}

/// What the error for a string that does not parse as a dict calls it: before
/// 8.6, C reads a dict with the list parser and reports that parser's error.
#[must_use]
pub fn parse_noun(release: tcl_dialect::TclVersion) -> &'static str {
    if release < tcl_dialect::TclVersion::V8_6 {
        "list"
    } else {
        "dict"
    }
}

/// Re-word a list-codec parse failure as the dict failure C reports from 8.6
/// ([`parse_noun`]).
///
/// `SetDictFromAny` uses the same element grammar with the type strings
/// `dict`/`DICTIONARY`; the shared list codec therefore supplies the structure
/// and this owner supplies the public noun. Already dict-specific messages pass
/// through unchanged.
#[must_use]
pub fn worded_parse_error(message: &str) -> String {
    if let Some(rest) = message.strip_prefix("list element in ") {
        format!("dict element in {rest}")
    } else if message == "unmatched open brace in list" {
        "unmatched open brace in dict".to_owned()
    } else if message == "unmatched open quote in list" {
        "unmatched open quote in dict".to_owned()
    } else {
        message.to_owned()
    }
}

fn ilen(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Find the value for `key` (string-compared) in `pairs`.
pub fn lookup<O: ValueOps>(
    ops: &mut O,
    pairs: &[(O::Value, O::Value)],
    key: &str,
) -> Option<O::Value> {
    lookup_text(ops, pairs, &TclText::from(key))
}

fn lookup_text<O: ValueOps>(
    ops: &mut O,
    pairs: &[(O::Value, O::Value)],
    key: &TclText,
) -> Option<O::Value> {
    pairs
        .iter()
        .find_map(|(k, v)| (ops.as_text(k) == *key).then(|| v.clone()))
}

/// Insert or update `key` in `pairs` (last value wins, position preserved).
pub fn upsert<O: ValueOps>(
    ops: &mut O,
    pairs: &mut Vec<(O::Value, O::Value)>,
    key: &O::Value,
    value: O::Value,
) {
    let ks = ops.as_text(key);
    let mut found = None;
    for (i, (k, _)) in pairs.iter().enumerate() {
        if ops.as_text(k) == ks {
            found = Some(i);
            break;
        }
    }
    match found {
        Some(i) => pairs[i].1 = value,
        None => pairs.push((key.clone(), value)),
    }
}

/// Key → position index over `pairs`, so the dict build commands can upsert
/// in O(1) instead of [`upsert`]'s O(N) linear scan.
fn index_of_pairs<O: ValueOps>(
    ops: &mut O,
    pairs: &[(O::Value, O::Value)],
) -> std::collections::HashMap<TclText, usize> {
    let mut index = std::collections::HashMap::with_capacity(pairs.len());
    for (i, (k, _)) in pairs.iter().enumerate() {
        index.insert(ops.as_text(k), i);
    }
    index
}

/// Bucket-array size produced by Tcl's native dict-copy operation.
///
/// `DupDictInternalRep` starts from four buckets and reinserts every live key;
/// it does not inherit deleted-entry history from the source object. Commands
/// that copy before transforming use this size as their new table's baseline.
fn copied_hash_bucket_count<O: ValueOps>(ops: &mut O, pairs: &[(O::Value, O::Value)]) -> usize {
    let mut table = TclStringHashOrder::default();
    for (key, _) in pairs {
        table.insert(&ops.as_bytes(key));
    }
    table.bucket_count()
}

/// [`upsert`] against a maintained key→position `index` (last value wins,
/// position preserved). Keeps the batch dict builders O(N) overall rather
/// than O(N²).
fn upsert_indexed<O: ValueOps>(
    ops: &mut O,
    pairs: &mut Vec<(O::Value, O::Value)>,
    index: &mut std::collections::HashMap<TclText, usize>,
    key: &O::Value,
    value: O::Value,
) {
    let ks = ops.as_text(key);
    if let Some(&i) = index.get(&ks) {
        pairs[i].1 = value;
    } else {
        index.insert(ks, pairs.len());
        pairs.push((key.clone(), value));
    }
}

/// `dict create ?key value ...?`.
pub fn create<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    create_invoked(ops, "dict create", args)
}

fn create_invoked<O: ValueOps>(
    ops: &mut O,
    invoked: &str,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    if args.len() % 2 != 0 {
        return Err(CmdError::wrong_args(&format!("{invoked} ?key value ...?")));
    }
    let mut pairs: Vec<(O::Value, O::Value)> = Vec::new();
    let mut index = std::collections::HashMap::new();
    for chunk in args.as_chunks::<2>().0 {
        upsert_indexed(ops, &mut pairs, &mut index, &chunk[0], chunk[1].clone());
    }
    Ok(ops.new_dict(pairs))
}

/// `key "…" not known in dictionary` with `TCL LOOKUP DICT <key>`, C's
/// refusal for a missing key on a `dict get`/`unset`/`with` path.
#[must_use]
pub fn key_not_known(key: &str) -> CmdError {
    CmdError::with_error_code(
        format!("key \"{key}\" not known in dictionary"),
        tcl_syntax::list::join_list(["TCL", "LOOKUP", "DICT", key]),
    )
}

/// `dict get dictionary ?key ...?` — descend nested keys; a missing key errors.
pub fn get<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    keys: &[O::Value],
) -> Result<O::Value, CmdError> {
    let mut cur = dict.clone();
    for k in keys {
        match ops.dict_lookup(&cur, k)? {
            Some(v) => cur = v,
            None => return Err(key_not_known(&ops.as_text(k).to_unicode())),
        }
    }
    // `dict get` parses its dictionary argument even with no keys, so a
    // malformed (odd-length) value errors (`dict get {a 1 b}` → "missing value
    // to go with key"). With keys present, each intermediate level was already
    // parsed in the loop, and `cur` is now a *leaf* value that must not itself
    // be dict-parsed — so validate only in the no-key case.
    if keys.is_empty() {
        ops.dict_len(&cur)?;
    }
    Ok(cur)
}

/// `dict exists dictionary key ?key ...?` — boolean, never errors on a missing key.
pub fn exists<O: ValueOps>(ops: &mut O, dict: &O::Value, keys: &[O::Value]) -> O::Value {
    let mut cur = dict.clone();
    for k in keys {
        match ops.dict_lookup(&cur, k) {
            Ok(Some(v)) => cur = v,
            Ok(None) | Err(_) => return ops.new_bool(false),
        }
    }
    ops.new_bool(true)
}

/// `dict keys dictionary ?globPattern?`.
pub fn keys<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    pattern: Option<&O::Value>,
) -> Result<O::Value, CmdError> {
    let pat = pattern.map(|p| ops.as_str(p).to_string());
    let model = ops.string_character_model();
    let pairs = ops.dict_pairs(dict)?;
    let mut out = Vec::new();
    for (k, _) in &pairs {
        let ks = ops.as_str(k);
        if pat
            .as_deref()
            .is_none_or(|p| utf_case_match_in(p, &ks, false, model))
        {
            out.push(k.clone());
        }
    }
    Ok(ops.new_list(out))
}

/// `dict values dictionary ?globPattern?`.
pub fn values<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    pattern: Option<&O::Value>,
) -> Result<O::Value, CmdError> {
    let pat = pattern.map(|p| ops.as_str(p).to_string());
    let model = ops.string_character_model();
    let pairs = ops.dict_pairs(dict)?;
    let mut out = Vec::new();
    for (_, v) in &pairs {
        let vs = ops.as_str(v);
        if pat
            .as_deref()
            .is_none_or(|p| utf_case_match_in(p, &vs, false, model))
        {
            out.push(v.clone());
        }
    }
    Ok(ops.new_list(out))
}

/// `dict size dictionary`.
pub fn size<O: ValueOps>(ops: &mut O, dict: &O::Value) -> Result<O::Value, CmdError> {
    let n = ops.dict_len(dict)?;
    Ok(ops.new_int(ilen(n)))
}

/// `dict info dictionary` — the implementation-defined, human-readable hash
/// table statistics Tcl produces.
///
/// The canonical pair seam first validates the value and collapses duplicate
/// keys. The shared Tcl hash-table owner then supplies both layout and
/// formatting, so every runtime reports one result for the same dictionary.
pub fn info<O: ValueOps>(ops: &mut O, dict: &O::Value) -> Result<O::Value, CmdError> {
    let pairs = ops.dict_pairs(dict)?;
    let mut table = TclStringHashOrder::default();
    if let Some(bucket_count) = ops.dict_hash_bucket_count(dict)? {
        table.retain_bucket_count(bucket_count);
    }
    for (key, _) in &pairs {
        table.insert(&ops.as_bytes(key));
    }
    Ok(ops.new_string(table.statistics()))
}

/// `dict filter dictionary key|value ?globPattern ...?` — keep entries whose key
/// (or value) matches **any** of the glob patterns (with no patterns, nothing
/// matches, so the result is empty). The `script` filter type is Family-B (it
/// evaluates a body per pair) and stays per-adapter — this returns `None` for it
/// and for an unhandled arg shape so the caller falls back.
///
/// `by_key` selects the `key` form vs `value`.
pub fn filter<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    by_key: bool,
    patterns: &[O::Value],
) -> Result<O::Value, CmdError> {
    let pats: Vec<String> = patterns.iter().map(|p| ops.as_str(p).to_string()).collect();
    let model = ops.string_character_model();
    let pairs = ops.dict_pairs(dict)?;
    let mut out: Vec<O::Value> = Vec::new();
    for (k, v) in pairs {
        let target = ops.as_str(if by_key { &k } else { &v });
        if pats
            .iter()
            .any(|p| utf_case_match_in(p, &target, false, model))
        {
            out.push(k);
            out.push(v);
        }
    }
    Ok(ops.new_list(out))
}

/// `dict merge ?dictionary ...?` — later dicts override earlier keys.
pub fn merge<O: ValueOps>(ops: &mut O, dicts: &[O::Value]) -> Result<O::Value, CmdError> {
    let mut acc: Vec<(O::Value, O::Value)> = Vec::new();
    let mut index = std::collections::HashMap::new();
    let mut unchanged = true;
    for (position, d) in dicts.iter().enumerate() {
        let pairs = ops.dict_pairs(d)?;
        unchanged &= position == 0 || pairs.is_empty();
        for (k, v) in pairs {
            upsert_indexed(ops, &mut acc, &mut index, &k, v);
        }
    }
    if let Some(first) = dicts.first().filter(|_| unchanged) {
        return Ok(first.clone());
    }
    Ok(ops.new_dict(acc))
}

/// `dict replace dictionary ?key value ...?` — the dict with the pairs upserted
/// (last value wins, position preserved). An odd number of `kv` args errors.
pub fn replace<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    kv: &[O::Value],
) -> Result<O::Value, CmdError> {
    replace_invoked(ops, "dict replace", dict, kv)
}

fn replace_invoked<O: ValueOps>(
    ops: &mut O,
    invoked: &str,
    dict: &O::Value,
    kv: &[O::Value],
) -> Result<O::Value, CmdError> {
    if kv.len() % 2 != 0 {
        return Err(CmdError::wrong_args(&format!(
            "{invoked} dictionary ?key value ...?"
        )));
    }
    let mut pairs = ops.dict_pairs(dict)?;
    let bucket_count = copied_hash_bucket_count(ops, &pairs);
    let mut index = index_of_pairs(ops, &pairs);
    for chunk in kv.as_chunks::<2>().0 {
        upsert_indexed(ops, &mut pairs, &mut index, &chunk[0], chunk[1].clone());
    }
    Ok(ops.new_dict_with_hash_bucket_count(pairs, bucket_count))
}

/// `dict remove dictionary ?key ...?` — the dict without the given keys (a
/// missing key is not an error). The result is canonicalised.
pub fn remove<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    keys: &[O::Value],
) -> Result<O::Value, CmdError> {
    let pairs = ops.dict_pairs(dict)?;
    let bucket_count = copied_hash_bucket_count(ops, &pairs);
    let drop: std::collections::HashSet<TclText> = keys.iter().map(|k| ops.as_text(k)).collect();
    let mut kept: Vec<(O::Value, O::Value)> = Vec::with_capacity(pairs.len());
    for (k, v) in pairs {
        if !drop.contains(&ops.as_text(&k)) {
            kept.push((k, v));
        }
    }
    Ok(ops.new_dict_with_hash_bucket_count(kept, bucket_count))
}

/// `dict` as it was given, once it is known to be a dictionary.
fn untouched<O: ValueOps>(ops: &mut O, dict: &O::Value) -> Result<O::Value, CmdError> {
    ops.dict_len(dict)?;
    Ok(dict.clone())
}

/// `dict getdef`/`getwithdefault dictionary ?key ...? key default` — like
/// [`get`] over a key path, but returns `default` when any key is absent (a
/// malformed dict or a non-dict intermediate value still errors).
pub fn getdef<O: ValueOps>(
    ops: &mut O,
    dict: &O::Value,
    keys: &[O::Value],
    default: &O::Value,
) -> Result<O::Value, CmdError> {
    let mut cur = dict.clone();
    for k in keys {
        match ops.dict_lookup(&cur, k)? {
            Some(v) => cur = v,
            None => return Ok(default.clone()),
        }
    }
    Ok(cur)
}

/// `dict filter`'s type word, in C table order (`filters[]`, `tclDictObj.c`):
/// `Tcl_GetIndexFromObj(…, "filterType", 0)`, so `k`/`s`/`v` abbreviate and
/// the empty word — a prefix of all three — is `ambiguous filterType ""`.
const FILTER_TYPES: crate::prefix::OptionTable<'static> =
    crate::prefix::OptionTable::abbreviating("filterType", &["key", "script", "value"]);

/// Dispatch a pure `dict` subcommand. `rest` is the args after the subcommand;
/// `invoked` is the command prefix for its arity diagnostic (either the
/// ensemble call or a separately invoked implementation command).
///
/// Returns `None` for the variable-mutating subcommands, which the caller's
/// adapter owns.
pub fn dispatch_canon<O: ValueOps>(
    ops: &mut O,
    invoked: &str,
    sub: &str,
    rest: &[O::Value],
    release: tcl_dialect::TclVersion,
) -> Option<Result<O::Value, CmdError>> {
    let wrong_args = |suffix| Some(Err(CmdError::wrong_args(&format!("{invoked} {suffix}"))));
    match sub {
        "create" => Some(create_invoked(ops, invoked, rest)),
        "get" => match rest.split_first() {
            Some((d, keys)) => Some(get(ops, d, keys)),
            None => wrong_args(get_usage(release)),
        },
        "exists" => match rest.split_first() {
            Some((d, keys)) if !keys.is_empty() => Some(Ok(exists(ops, d, keys))),
            _ => wrong_args("dictionary key ?key ...?"),
        },
        "keys" => match rest {
            [d] => Some(keys(ops, d, None)),
            [d, p] => Some(keys(ops, d, Some(p))),
            _ => wrong_args("dictionary ?pattern?"),
        },
        "values" => match rest {
            [d] => Some(values(ops, d, None)),
            [d, p] => Some(values(ops, d, Some(p))),
            _ => wrong_args("dictionary ?pattern?"),
        },
        "size" => match rest {
            [d] => Some(size(ops, d)),
            _ => wrong_args("dictionary"),
        },
        "info" => match rest {
            [d] => Some(info(ops, d)),
            _ => wrong_args("dictionary"),
        },
        "merge" => Some(merge(ops, rest)),
        // `key`/`value` are pure (glob); `script` is Family-B → `None` so the
        // caller's adapter handles it. The filterType is validated *before* the
        // dict is parsed (tclsh: `dict filter {a b c} bogus` is a bad-filterType
        // error, not a bad-dict one).
        "filter" => match (rest.first(), rest.get(1)) {
            (Some(dict), Some(ft)) => match FILTER_TYPES.index_of_str(ops.as_str(ft).as_ref()) {
                Ok(which @ (0 | 2))
                    if rest.len() != 3 && release < tcl_dialect::TclVersion::V8_6 =>
                {
                    let kind = if which == 0 { "key" } else { "value" };
                    wrong_args(&format!("dictionary {kind} globPattern"))
                }
                Ok(0) => Some(filter(ops, dict, true, &rest[2..])),
                Ok(2) => Some(filter(ops, dict, false, &rest[2..])),
                Ok(_) => None,
                Err(e) => Some(Err(e)),
            },
            _ => wrong_args("dictionary filterType ?arg ...?"),
        },
        "replace" => match rest.split_first() {
            Some((d, [])) if release < tcl_dialect::TclVersion::V8_6 => Some(untouched(ops, d)),
            Some((d, kv)) => Some(replace_invoked(ops, invoked, d, kv)),
            None => wrong_args("dictionary ?key value ...?"),
        },
        "remove" => match rest.split_first() {
            Some((d, [])) if release < tcl_dialect::TclVersion::V8_6 => Some(untouched(ops, d)),
            Some((d, keys))
                if release >= tcl_dialect::TclVersion::V9_1
                    && !keys.is_empty()
                    && keys
                        .iter()
                        .all(|key| matches!(ops.dict_lookup(d, key), Ok(None))) =>
            {
                Some(untouched(ops, d))
            }
            Some((d, keys)) => Some(remove(ops, d, keys)),
            None => wrong_args("dictionary ?key ...?"),
        },
        // `dict getdef`/`getwithdefault dictionary ?key ...? key default` — needs
        // the dict, at least one key, and a default (≥ 3 args). The usage echoes
        // the invoked sub-name.
        "getdef" | "getwithdefault" => {
            if rest.len() < 3 {
                wrong_args("dictionary ?key ...? key default")
            } else {
                let dict = &rest[0];
                let default = &rest[rest.len() - 1];
                let keys = &rest[1..rest.len() - 1];
                Some(getdef(ops, dict, keys, default))
            }
        }
        _ => None,
    }
}
