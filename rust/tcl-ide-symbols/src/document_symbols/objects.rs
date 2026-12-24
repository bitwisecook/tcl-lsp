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

//! Outline entries for objects that `oo::objdefine` gives methods of their own
//! (issue #2597): the object, with those methods as its children.

use std::collections::{BTreeMap, HashSet};

use tcl_binding::declarations::ObjectMethodDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_names::variable_queries::source_frame_extent;
use tcl_lexer::{LineIndex, Span};

use super::{DocumentSymbol, SymbolKind, merge_ranges, method_symbol, span_to_range};

/// Add the objects to `symbols`, each inside the procedure or namespace that
/// defines it.
pub(super) fn add_object_symbols(
    source: &str,
    analysis: &AnalysisResult,
    symbols: &mut Vec<DocumentSymbol>,
) {
    let mut objects: BTreeMap<_, Vec<&ObjectMethodDef>> = BTreeMap::new();
    for (name, records) in &analysis.object_methods {
        for record in records.iter().filter(|r| !r.def.name_span.is_empty()) {
            let frame = source_frame_extent(analysis, record.objdefine_offset);
            objects
                .entry((name.as_str(), frame))
                .or_default()
                .push(record);
        }
    }
    let line_index = LineIndex::new(source);
    // A class lists the methods of its own class object, and a loop files one
    // declaration under its variable and each object.
    let mut listed: HashSet<Span> = analysis
        .all_classes
        .values()
        .flat_map(|class| class.class_methods.values())
        .map(|method| method.name_span)
        .collect();
    for ((name, _), mut records) in objects {
        records.sort_by_key(|record| record.def.name_span.start());
        let receiver = records[0].objdefine_offset;
        let children: Vec<_> = records
            .iter()
            .filter(|record| listed.insert(record.def.name_span))
            .map(|record| method_symbol(source, &record.def, &line_index, false))
            .collect();
        if children.is_empty() {
            continue;
        }
        let word = source.get(receiver as usize..).map_or(0, |rest| {
            rest.find(char::is_whitespace).unwrap_or(rest.len())
        });
        let end = receiver.saturating_add(u32::try_from(word).unwrap_or(u32::MAX));
        let selection_range = span_to_range(source, &line_index, Span::new(receiver, end));
        let object = DocumentSymbol {
            name: name.to_owned(),
            detail: Some("object".to_owned()),
            kind: SymbolKind::Object,
            range: children.iter().fold(selection_range, |range, child| {
                merge_ranges(range, child.range)
            }),
            selection_range,
            children,
        };
        place(symbols, object);
    }
}

fn place(symbols: &mut Vec<DocumentSymbol>, object: DocumentSymbol) {
    match symbols
        .iter_mut()
        .find(|outer| super::strictly_contains(outer.range, object.range))
    {
        Some(outer) => place(&mut outer.children, object),
        None => symbols.push(object),
    }
}
