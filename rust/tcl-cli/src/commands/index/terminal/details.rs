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

use std::borrow::Cow;
use std::collections::BTreeSet;

use serde_json::Value;

use crate::tui::tree::TreeModel;

use super::super::relations::child_pointer;
use super::clean;

// Keep expansion responsive for discovery inventories and evidence maps with
// thousands of entries. Every slice is reachable through its own branch.
const PAGE: usize = 64;

pub(super) struct Details<'a> {
    fields: Vec<Field<'a>>,
    assembly: Option<&'a str>,
    linked: &'a BTreeSet<String>,
}

struct Field<'a> {
    name: Cow<'a, str>,
    key: Cow<'a, str>,
    node: Node<'a>,
}

#[derive(Clone, Copy)]
enum Node<'a> {
    Value(&'a Value),
    Page {
        value: &'a Value,
        start: usize,
        end: usize,
    },
}

impl<'a> Details<'a> {
    pub(super) fn new(
        record: &'a Value,
        assembly: Option<usize>,
        cursor: usize,
        linked: &'a BTreeSet<String>,
    ) -> Self {
        if let Some(function) = assembly.and_then(|index| record["disassembly"].get(index)) {
            let mut fields = Vec::new();
            if let Some(instruction) = function["instructions"].get(cursor) {
                fields.push(Field {
                    name: "Instruction".into(),
                    key: "Instruction".into(),
                    node: Node::Value(instruction),
                });
            }
            fields.push(Field {
                name: "Function text".into(),
                key: "Function text".into(),
                node: Node::Value(&function["text"]),
            });
            if let Some(validation) = record.get("validation") {
                fields.push(Field {
                    name: "Validation".into(),
                    key: "validation".into(),
                    node: Node::Value(validation),
                });
            }
            return Self {
                fields,
                assembly: function["text"].as_str(),
                linked,
            };
        }
        let fields = record
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(name, _)| name.as_str() != "links")
            .map(|(name, value)| Field {
                name: name.as_str().into(),
                key: name.as_str().into(),
                node: Node::Value(value),
            })
            .collect::<Vec<_>>();
        let mut details = Self {
            fields,
            assembly: None,
            linked,
        };
        details
            .fields
            .sort_by_key(|field| match field.name.as_ref() {
                "validation" => 0,
                // registry-axis-ok: irreducible — index inspection data fields; until never
                "source" | "producer" => 1,
                "facts" | "contents" | "registrations" => 2,
                "links" | "eviction" => 4,
                _ => 3,
            });
        details
    }

    fn field(&self, path: &[usize]) -> Option<Field<'_>> {
        let (&first, children) = path.split_first()?;
        let root = self.fields.get(first)?;
        let mut field = Field {
            name: Cow::Borrowed(&root.name),
            key: Cow::Borrowed(&root.key),
            node: root.node,
        };
        for &index in children {
            field = field.node.child(index)?;
        }
        Some(field)
    }

    pub(super) fn pointer(&self, path: &[usize]) -> Option<String> {
        if self.assembly.is_some() {
            return None;
        }
        let (&first, children) = path.split_first()?;
        let root = self.fields.get(first)?;
        let mut node = root.node;
        let mut pointer = child_pointer("", &root.key);
        for &index in children {
            let field = node.child(index)?;
            node = field.node;
            if matches!(node, Node::Value(_)) {
                pointer = child_pointer(&pointer, &field.key);
            }
        }
        matches!(node, Node::Value(_)).then_some(pointer)
    }

    pub(super) fn path_to(&self, property: &str) -> Option<Vec<usize>> {
        let mut keys = property
            .strip_prefix('/')?
            .split('/')
            .map(|part| part.replace("~1", "/").replace("~0", "~"));
        let root = keys.next()?;
        let index = self.fields.iter().position(|field| field.key == root)?;
        let mut path = vec![index];
        let Node::Value(mut value) = self.fields[index].node else {
            return None;
        };
        for key in keys {
            let index = if let Some(fields) = value.as_object() {
                fields.keys().position(|field| field == &key)?
            } else {
                key.parse::<usize>()
                    .ok()
                    .filter(|index| index.to_string() == key)?
            };
            if length(value) > PAGE {
                path.extend([index / PAGE, index % PAGE]);
            } else {
                path.push(index);
            }
            value = entry(value, index)?.node.value()?;
        }
        Some(path)
    }

    pub(super) fn preview(
        &self,
        selection: Option<&[usize]>,
    ) -> Option<(Cow<'_, str>, Cow<'_, str>)> {
        if let Some(field) = selection.and_then(|path| self.field(path))
            && let Some(value) = field.node.scalar()
        {
            return Some((field.name, value));
        }
        self.assembly
            .map(|text| ("Disassembly".into(), text.into()))
    }
}

impl TreeModel for Details<'_> {
    fn child_count(&self, path: &[usize]) -> usize {
        if path.is_empty() {
            self.fields.len()
        } else {
            self.field(path).map_or(0, |field| field.node.child_count())
        }
    }

    fn label(&self, path: &[usize]) -> String {
        let Some(field) = self.field(path) else {
            return String::new();
        };
        let mut label = clean(&field.name).replace('\n', "\\n").replace('\t', "\\t");
        if let Some(value) = field.node.scalar() {
            let text = value.lines().next().unwrap_or_default();
            let mut preview = text.chars();
            let head = preview.by_ref().take(96).collect::<String>();
            label.push_str(" · ");
            label.push_str(&clean(&head));
            if preview.next().is_some() || text.len() != value.len() {
                label.push('…');
            }
        } else if let Node::Value(value) = field.node {
            let length = length(value);
            let unit = if value.is_array() { "items" } else { "fields" };
            label = format!("{label} · {length} {unit}");
        }
        if self
            .pointer(path)
            .is_some_and(|pointer| self.linked.contains(&pointer))
        {
            label.push_str("  →");
        }
        label
    }
}

impl<'a> Node<'a> {
    fn value(self) -> Option<&'a Value> {
        match self {
            Self::Value(value) => Some(value),
            Self::Page { .. } => None,
        }
    }

    fn child_count(self) -> usize {
        match self {
            Self::Value(value) => {
                let size = length(value);
                if size > PAGE {
                    size.div_ceil(PAGE)
                } else {
                    size
                }
            }
            Self::Page { start, end, .. } => end - start,
        }
    }

    fn child(self, index: usize) -> Option<Field<'a>> {
        match self {
            Self::Page { value, start, end } => {
                let index = start + index;
                (index < end).then(|| entry(value, index)).flatten()
            }
            Self::Value(value) => {
                let length = length(value);
                if length <= PAGE {
                    return entry(value, index);
                }
                let start = index * PAGE;
                let end = (start + PAGE).min(length);
                (start < end).then(|| Field {
                    name: format!("Entries {}–{end}", start + 1).into(),
                    key: "".into(),
                    node: Self::Page { value, start, end },
                })
            }
        }
    }

    fn scalar(self) -> Option<Cow<'a, str>> {
        match self {
            Self::Value(Value::String(text)) => Some(text.as_str().into()),
            Self::Value(Value::Bool(value)) => Some(if *value { "true" } else { "false" }.into()),
            Self::Value(Value::Number(value)) => Some(value.to_string().into()),
            Self::Value(Value::Null) => Some("None".into()),
            _ => None,
        }
    }
}

fn length(value: &Value) -> usize {
    match value {
        Value::Array(values) => values.len(),
        Value::Object(values) => values.len(),
        _ => 0,
    }
}

fn entry(value: &Value, index: usize) -> Option<Field<'_>> {
    if let Some(fields) = value.as_object() {
        let (key, value) = fields.iter().nth(index)?;
        return Some(Field {
            name: key.as_str().into(),
            key: key.as_str().into(),
            node: Node::Value(value),
        });
    }
    let value = value.as_array()?.get(index)?;
    let identity = ["label", "name", "uri", "key"]
        .into_iter()
        .find_map(|field| value[field].as_str());
    let ordinal = index + 1;
    let name = identity.map_or_else(|| ordinal.to_string(), |name| format!("{ordinal}. {name}"));
    Some(Field {
        name: name.into(),
        key: index.to_string().into(),
        node: Node::Value(value),
    })
}
