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

//! Index advice from one sealed source schema and its original operands.

use tcl_core_types::DiagCode;
use tcl_registry::{SourceIndexBounds as Kind, SourceIndexBoundsInvocation};

use super::{
    absolute_index, describe_index, describe_index_string, pair_slice_empty, range_slice_empty,
    resolve_index,
};
use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::{
    DiagnosticSubject,
    types::{Diagnostic, Severity},
};

pub(in crate::analyser) fn original_index_diagnostics(
    original: &OriginalDiagnosticInvocation,
) -> Vec<Diagnostic> {
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let Some(selected) = original
        .with_schema(tcl_binding::registry_invocation::source_schema_queries::index_bounds)
        .flatten()
    else {
        return Vec::new();
    };
    let Some(dialect) = selected.dialect else {
        return Vec::new();
    };
    match selected.operation {
        Kind::ListIndex => list_indices(original, &selected, dialect),
        Kind::ListRange | Kind::ListReplace => list_pair(original, &selected, dialect),
        Kind::StringIndex | Kind::StringInsert => string_single(original, &selected, dialect),
        Kind::StringRange | Kind::StringReplace => string_pair(original, &selected, dialect),
    }
}

fn report(
    original: &OriginalDiagnosticInvocation,
    code: DiagCode,
    first: usize,
    last: usize,
    message: String,
) -> Vec<Diagnostic> {
    // A range must be original contiguous written operands. Captured values
    // keep their earlier single-word anchor and original effective ordinal.
    let Some(first_word) = original.word(first) else {
        return Vec::new();
    };
    if first_word.image() != original.head().image() {
        return Vec::new();
    }
    let kind = RegistrySourceDiagnosticKind::IndexBounds;
    let Some(subject) = original
        .subject_range(kind, first..=last)
        .or_else(|| original.subject(kind, Some(first)))
    else {
        return Vec::new();
    };
    let DiagnosticSubject::RegistrySource(ref source) = subject else {
        return Vec::new();
    };
    vec![Diagnostic::new(code, source.span(), message, Severity::Warning).with_subject(subject)]
}

fn list_indices(
    original: &OriginalDiagnosticInvocation,
    selected: &SourceIndexBoundsInvocation,
    dialect: tcl_native_model::InvocationDialect,
) -> Vec<Diagnostic> {
    let start = selected.arguments.start;
    let Some(mut list) = original.literal(start).map(str::to_owned) else {
        return Vec::new();
    };
    for argument in start + 1..selected.arguments.end {
        let (Ok(values), Some(text)) = (
            dialect.word_values.split_list(&list).map(|values| {
                values
                    .into_iter()
                    .map(std::borrow::Cow::into_owned)
                    .collect::<Vec<_>>()
            }),
            original.literal(argument),
        ) else {
            return Vec::new();
        };
        let Ok(length) = i64::try_from(values.len()) else {
            return Vec::new();
        };
        let Some(index) = resolve_index(text, length, dialect.numbers) else {
            return Vec::new();
        };
        if !(0..length).contains(&index) {
            return report(
                original,
                DiagCode::W230,
                argument,
                argument,
                format!(
                    "Index '{}' {}; lindex silently returns empty string.",
                    text.trim(),
                    describe_index(index, length)
                ),
            );
        }
        if argument + 1 < selected.arguments.end {
            let Ok(index) = usize::try_from(index) else {
                return Vec::new();
            };
            list.clone_from(&values[index]);
        }
    }
    Vec::new()
}

fn list_pair(
    original: &OriginalDiagnosticInvocation,
    selected: &SourceIndexBoundsInvocation,
    dialect: tcl_native_model::InvocationDialect,
) -> Vec<Diagnostic> {
    let start = selected.arguments.start;
    let (Some(list), Some(lo_text), Some(hi_text)) = (
        original.literal(start),
        original.literal(start + 1),
        original.literal(start + 2),
    ) else {
        return Vec::new();
    };
    let Ok(values) = dialect.word_values.split_list(list) else {
        return Vec::new();
    };
    let Ok(length) = i64::try_from(values.len()) else {
        return Vec::new();
    };
    let (Some(lo), Some(hi)) = (
        resolve_index(lo_text, length, dialect.numbers),
        resolve_index(hi_text, length, dialect.numbers),
    ) else {
        return Vec::new();
    };
    let first_past_end =
        selected.operation == Kind::ListReplace && length > 0 && lo.max(0) >= length;
    let raises = first_past_end
        .then(|| tcl_dialect::TclVersion::lreplace_first_past_end_raises_for(dialect.tcl_version))
        .flatten();
    let empty = if selected.operation == Kind::ListRange {
        range_slice_empty(lo, hi, length)
    } else {
        pair_slice_empty(lo, hi, length)
    };
    if !empty && raises != Some(true) {
        return Vec::new();
    }
    let raise_message;
    let verb = if raises == Some(true) {
        raise_message = format!(
            "lreplace raises 'list doesn't contain element {lo_text}' on this release (first index past a non-empty list; Tcl 8.6 appends)"
        );
        raise_message.as_str()
    } else if selected.operation == Kind::ListRange {
        "lrange slice is empty"
    } else if lo < 0 && hi < 0 {
        "lreplace prepends instead of replacing (both indices resolve before the list)"
    } else if lo >= length && hi >= length && first_past_end && raises.is_none() {
        "lreplace appends instead of replacing (both indices resolve past the list; Tcl 8.4/8.5 raise)"
    } else if lo >= length && hi >= length {
        "lreplace appends instead of replacing (both indices resolve past the list)"
    } else {
        "lreplace touches no element (first > last after clamping)"
    };
    report(
        original,
        DiagCode::W230,
        start + 1,
        start + 2,
        format!(
            "{verb}: first='{lo_text}' resolves to {lo}, last='{hi_text}' resolves to {hi} (list has {length} element{}).",
            if length == 1 { "" } else { "s" }
        ),
    )
}

fn string_length(
    original: &OriginalDiagnosticInvocation,
    argument: usize,
    dialect: tcl_native_model::InvocationDialect,
) -> Option<i64> {
    let count = tcl_dialect::StringCharacterModel::count_authored(
        dialect.characters,
        original.literal(argument)?,
    )?;
    i64::try_from(count).ok()
}

fn string_single(
    original: &OriginalDiagnosticInvocation,
    selected: &SourceIndexBoundsInvocation,
    dialect: tcl_native_model::InvocationDialect,
) -> Vec<Diagnostic> {
    let start = selected.arguments.start;
    let Some(text) = original.literal(start + 1) else {
        return Vec::new();
    };
    let text = text.trim();
    if absolute_index(text, dialect.numbers).is_some_and(|index| index < 0) {
        let message = if selected.operation == Kind::StringInsert {
            format!(
                "string insert: index '{text}' is negative; the insertion position is clamped to the beginning."
            )
        } else {
            format!("string index: index '{text}' is negative; result is empty.")
        };
        return report(original, DiagCode::W232, start + 1, start + 1, message);
    }
    if selected.operation == Kind::StringIndex
        && let Some(length) = string_length(original, start, dialect)
        && let Some(index) = resolve_index(text, length, dialect.numbers)
        && !(0..length).contains(&index)
    {
        return report(
            original,
            DiagCode::W232,
            start + 1,
            start + 1,
            format!(
                "string index: '{text}' {}; returns empty string.",
                describe_index_string(index, length)
            ),
        );
    }
    Vec::new()
}

fn string_pair(
    original: &OriginalDiagnosticInvocation,
    selected: &SourceIndexBoundsInvocation,
    dialect: tcl_native_model::InvocationDialect,
) -> Vec<Diagnostic> {
    let start = selected.arguments.start;
    let (Some(first), Some(last)) = (original.literal(start + 1), original.literal(start + 2))
    else {
        return Vec::new();
    };
    let operation = if selected.operation == Kind::StringRange {
        "range"
    } else {
        "replace"
    };
    let verb = if selected.operation == Kind::StringRange {
        "slice is empty"
    } else {
        "replace is a no-op"
    };
    if let (Some(lo), Some(hi)) = (
        absolute_index(first.trim(), dialect.numbers),
        absolute_index(last.trim(), dialect.numbers),
    ) && lo < 0
        && hi < 0
    {
        return report(
            original,
            DiagCode::W232,
            start + 1,
            start + 2,
            format!("string {operation}: both indices are negative ('{first}', '{last}'); {verb}."),
        );
    }
    let Some(length) = string_length(original, start, dialect) else {
        return Vec::new();
    };
    let (Some(lo), Some(hi)) = (
        resolve_index(first, length, dialect.numbers),
        resolve_index(last, length, dialect.numbers),
    ) else {
        return Vec::new();
    };
    if !range_slice_empty(lo, hi, length) {
        return Vec::new();
    }
    report(
        original,
        DiagCode::W232,
        start + 1,
        start + 2,
        format!(
            "string {operation}: {verb}: first='{first}' resolves to {lo}, last='{last}' resolves to {hi} (string has {length} character{}).",
            if length == 1 { "" } else { "s" }
        ),
    )
}
