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

//! F5 BIG-IP `*.conf` handling.
//!
//! A BIG-IP config is **not** Tcl source: it is a tree of
//! `module object-type identifier { ... }` stanzas (with embedded Tcl
//! only inside `ltm rule` bodies). The native server detects a
//! canonical BIG-IP basename on `did_open`, routes the document to
//! this module for the outline, and suppresses the general Tcl
//! analyser so its diagnostics (W123 / E002 / W210, the encrypted
//! `$M$…$` marker mis-read as a `$var`) never leak.
//!
//! Two pieces live here:
//!
//! * [`is_bigip_conf_name`] — the basename → BIG-IP test
//!   (`bigip.conf`, `bigip_base.conf`, …).
//! * [`document_symbols`] — a `module → kind → object` outline built
//!   directly from the stanza headers, using the
//!   [`BigipRegistry`](tcl_bigip::schema::BigipRegistry) object-type
//!   index for longest-prefix `(module, object-type)` resolution.
//!   Nameless global singletons (`auth password-policy`,
//!   `net self-allow`, …) fall back to their kind label so no outline
//!   symbol ever carries an empty `name`.

use std::collections::BTreeMap;

use rustc_hash::FxHashSet;
use tcl_bigip::parser::{ObjectTypeIndex, block_spans, brace_regions, parse_generic_header};

use tcl_bigip::schema::{BigipPropertySpec, BigipRegistry, ValueKind};
use tcl_lexer::LineIndex;

use tcl_ide_model::positions::LspRange;
use tcl_lsp_core::code_actions::{ActionCommand, ActionKind, CodeAction};
use tcl_lsp_core::document_symbols::{DocumentSymbol, LineRange, SymbolKind};
use tcl_lsp_core::folding::{FoldKind, FoldingRange};

/// Return `true` when `uri`'s basename is a canonical BIG-IP config
/// name (`bigip.conf`, `bigip_base.conf`, …).
///
/// The names themselves live on the `f5-bigip` profile's `filenames` axis in
/// the dialect catalogue, which is what the editors' generator projects into
/// each editor's per-language `filenames` list.  A private list here would be
/// invisible to the editors, so VS Code would contribute no `filenames` and a
/// `bigip.conf` would never associate.
#[must_use]
pub fn is_bigip_conf_name(uri: &str) -> bool {
    let basename = uri.rsplit(['/', '\\']).next().unwrap_or(uri);
    let lower = basename.to_ascii_lowercase();
    // Filename claims live on the canonical profile; DetectionFacts only
    // carries extensions and shebangs.
    tcl_lsp_core::profile_for_dialect("f5-bigip")
        .filenames
        .contains(&lower.as_str())
}

/// Return `true` when the document a protocol URI names has a canonical
/// BIG-IP config basename.
///
/// The basename is the URI path's last segment, percent-decoded — on any
/// scheme, so a remote or virtual workspace document is named the way its
/// host named it. Decoded data stays data: an encoded `%2E` is the `.` it
/// spells, and a literal backslash in a POSIX name is part of that name, not
/// a separator. A URI that does not parse, or whose last segment does not
/// decode to Unicode, names nothing here. This selects only the analyser
/// route; it reads no file and proves nothing about the document's content.
#[must_use]
pub fn is_bigip_conf_uri(uri: &str) -> bool {
    let Ok(parsed) = fluent_uri::Uri::parse(uri) else {
        return false;
    };
    let path = parsed.path();
    let segment = path.rsplit_once('/').map_or(path, |(_, last)| last);
    let Ok(basename) = segment.decode().to_string() else {
        return false;
    };
    tcl_lsp_core::profile_for_dialect("f5-bigip")
        .filenames
        .contains(&basename.to_ascii_lowercase().as_str())
}

/// One grouped outline leaf: object name, its range, and the header's
/// start byte (used only to sort entries within a kind group).
type Entry = (String, LineRange, usize);

/// Compute folding ranges for a BIG-IP config.
///
/// A `.conf` is not Tcl source, so the Tcl folding walk finds nothing in it
/// beyond comment blocks: every stanza — `ltm virtual … { … }` and each of
/// its nested `profiles { … }` / `records { … }` sub-blocks — stays
/// unfoldable.  This is the config-shaped equivalent: a brace-balanced scan
/// that folds every multi-line `{ … }` region at any depth, plus the same
/// comment-block folds the Tcl provider emits.
///
/// The embedded Tcl inside an `ltm rule` body folds through the same scan —
/// its `when` / `if` / `foreach` blocks are brace regions like any other.
///
/// Regions are properly nested by construction (they come off a brace
/// stack), so no overlap normalisation is needed.  The end line is the line
/// *before* the closing brace, matching the Tcl provider so the `}` stays
/// visible when a region is collapsed.
#[must_use]
pub fn folding_ranges(source: &str) -> Vec<FoldingRange> {
    if source.is_empty() {
        return Vec::new();
    }
    let line_index = LineIndex::new(source);
    let mut seen: FxHashSet<(u32, u32)> = FxHashSet::default();
    let mut ranges: Vec<FoldingRange> = Vec::new();

    for (open, close) in brace_regions(source) {
        let (Ok(open), Ok(close)) = (u32::try_from(open), u32::try_from(close)) else {
            continue;
        };
        let start_line = line_index.line_at(open);
        // The closing brace's own line stays visible, so the fold ends on
        // the line above it — a single-line `{ … }` folds to nothing.
        let Some(end_line) = line_index.line_at(close).checked_sub(1) else {
            continue;
        };
        if end_line <= start_line || !seen.insert((start_line, end_line)) {
            continue;
        }
        ranges.push(FoldingRange {
            start_line,
            end_line,
            kind: FoldKind::Region,
        });
    }

    collect_extracted_comment_folds(source, &line_index, &mut seen, &mut ranges);
    ranges.sort_by_key(|r| (r.start_line, std::cmp::Reverse(r.end_line)));
    ranges
}

/// Collect comment facts from the real tmsh and iRule regions instead of
/// lexing a whole `.conf` as one Tcl script.  At file scope every stanza is a
/// braced word, so that view necessarily hides its interior comments.
///
/// The tmsh extractor gives us only actual stanza bodies, and the iRule
/// extractor gives us the exact Tcl body of an `ltm`/`gtm rule`; this keeps a
/// `#` in quoted or braced data inert while preserving absolute source lines.
fn collect_extracted_comment_folds(
    source: &str,
    line_index: &LineIndex,
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
) {
    let tmsh_config = tcl_lexer::LexerConfig::for_file_dialect("f5-tmsh");
    tcl_lsp_core::folding::collect_comment_folds(source, tmsh_config, seen, ranges);
    let bigip_registry = BigipRegistry::build();
    let header_types = ObjectTypeIndex::build(&bigip_registry);
    for block in block_spans(source) {
        let body_start = block.body.start;
        let body = &source[block.body.clone()];
        let properties = parse_generic_header(&source[block.header.clone()], &header_types)
            .and_then(|(module, object_type, _)| {
                bigip_registry
                    .get_by_header(&module, &object_type)
                    .map(|spec| spec.properties)
            })
            .unwrap_or_default();
        collect_tmsh_comment_folds(
            body,
            body_start,
            line_index,
            properties,
            tmsh_config,
            seen,
            ranges,
        );
    }

    let irules_profile = tcl_lsp_core::profile_for_dialect("f5-irules");
    let irules_registry = tcl_lsp_core::registry_for_dialect_profile(irules_profile);
    for rule in tcl_bigip::rule_extract::find_embedded_rules(source) {
        let Some(body) = source.get(rule.body_start_offset..rule.body_end_offset) else {
            continue;
        };
        let facts: FxHashSet<u32> = tcl_compiler::analyser::utils::script_comment_facts(
            body,
            tcl_lexer::LexerConfig::for_file_dialect("f5-irules"),
            irules_registry.facts(),
        )
        .into_iter()
        .filter_map(|fact| u32::try_from(fact.line).ok())
        .collect();
        tcl_lsp_core::folding::collect_comment_folds_from_facts(
            body,
            line_index.line_at(u32::try_from(rule.body_start_offset).unwrap_or(u32::MAX)),
            &facts,
            seen,
            ranges,
        );
    }
}

/// Recurse only into tmsh values the BIG-IP schema declares structured.  The
/// parser supplies exact value spans, so a braced string property (such as a
/// description) cannot be mistaken for a nested config region.
fn collect_tmsh_comment_folds(
    body: &str,
    body_offset: usize,
    document_lines: &LineIndex,
    properties: &'static [BigipPropertySpec],
    config: tcl_lexer::LexerConfig,
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
) {
    let facts = tcl_lexer::comment_line_starts(body, config)
        .into_iter()
        .collect();
    tcl_lsp_core::folding::collect_comment_folds_from_facts(
        body,
        document_lines.line_at(u32::try_from(body_offset).unwrap_or(u32::MAX)),
        &facts,
        seen,
        ranges,
    );

    for (key, property) in tcl_bigip::parser::helpers::parse_properties_with_spans(body) {
        let Some(schema) = properties.iter().find(|schema| schema.name == key) else {
            continue;
        };
        if !matches!(
            schema.value_type,
            ValueKind::List | ValueKind::Block | ValueKind::Object
        ) && !schema.is_block()
        {
            continue;
        }
        let (Some(value_start), Some(value_end)) = (property.value_start, property.value_end)
        else {
            continue;
        };
        let Some(raw_value) = body.get(value_start..value_end) else {
            continue;
        };
        let leading = raw_value.len().saturating_sub(raw_value.trim_start().len());
        let trailing = raw_value.len().saturating_sub(raw_value.trim_end().len());
        let start = value_start.saturating_add(leading);
        let end = value_end.saturating_sub(trailing);
        if end <= start + 1 || body.as_bytes().get(start) != Some(&b'{') {
            continue;
        }
        let Some(nested) = body.get(start + 1..end - 1) else {
            continue;
        };
        collect_tmsh_comment_folds(
            nested,
            body_offset.saturating_add(start + 1),
            document_lines,
            schema.block,
            config,
            seen,
            ranges,
        );
    }
}

/// Build a `module → kind → object` outline for a BIG-IP config.
///
/// A three-level tree
/// where the leaf is each object's full path, falling back to the kind
/// label for nameless global singletons so no symbol carries an empty
/// `name`. A non-BIG-IP / empty document yields an empty list.
#[must_use]
pub fn document_symbols(source: &str) -> Vec<DocumentSymbol> {
    if source.is_empty() {
        return Vec::new();
    }
    let registry = BigipRegistry::build();
    let otypes = ObjectTypeIndex::build(&registry);
    let line_index = LineIndex::new(source);

    // Group by module → object-type → [(name, range, start byte)].
    // `BTreeMap` keeps modules and kinds in stable sorted order.
    let mut grouped: BTreeMap<String, BTreeMap<String, Vec<Entry>>> = BTreeMap::new();

    for block in block_spans(source) {
        let Some((module, object_type, identifier)) =
            parse_generic_header(&source[block.header.clone()], &otypes)
        else {
            continue;
        };
        // A nameless global singleton (empty identifier) would make an
        // empty `DocumentSymbol.name`, which VS Code rejects for the
        // whole outline — fall back to the kind label.
        let name = if identifier.is_empty() {
            object_type.clone()
        } else {
            identifier
        };
        let range = offsets_to_range(source, &line_index, block.header.start, block.range().end);
        grouped
            .entry(module)
            .or_default()
            .entry(object_type)
            .or_default()
            .push((name, range, block.header.start));
    }

    let mut out = Vec::new();
    for (module, kinds) in grouped {
        let mut kind_symbols = Vec::new();
        for (kind, mut entries) in kinds {
            entries.sort_by_key(|(_, _, off)| *off);
            let object_symbols: Vec<DocumentSymbol> = entries
                .iter()
                .map(|(name, range, _)| DocumentSymbol {
                    name: name.clone(),
                    detail: None,
                    kind: SymbolKind::Variable,
                    range: *range,
                    selection_range: *range,
                    children: Vec::new(),
                })
                .collect();
            let kind_range = span_of(&entries);
            kind_symbols.push(DocumentSymbol {
                name: kind,
                detail: None,
                kind: SymbolKind::Class,
                range: kind_range,
                selection_range: kind_range,
                children: object_symbols,
            });
        }
        let module_range = span_over_children(&kind_symbols);
        out.push(DocumentSymbol {
            name: module,
            detail: None,
            kind: SymbolKind::Module,
            range: module_range,
            selection_range: module_range,
            children: kind_symbols,
        });
    }
    out
}

/// One parsed top-level stanza: its `(module, object_type, identifier)`
/// header decomposition and the [`LineRange`] of the whole `… { … }`
/// block.  `identifier` is empty for nameless global singletons.
pub(crate) struct Stanza {
    /// tmsh module word (`"ltm"`, `"auth"`, …).
    pub module: String,
    /// tmsh object-type (`"pool"`, `"partition"`, `"profile http"`, …).
    pub object_type: String,
    /// Object identifier / full path (`"/Common/web_pool"`, `"Tenant_A"`),
    /// or empty for a nameless singleton.
    pub identifier: String,
    /// Source range of the entire stanza.
    pub range: LineRange,
}

/// Parse every top-level stanza of a BIG-IP config into [`Stanza`]s, in
/// source order.  Shares the same `block_spans` / `parse_generic_header`
/// machinery the outline ([`document_symbols`]) uses, so the
/// code-action provider sees exactly the same object decomposition the
/// outline does.  A non-BIG-IP / empty document yields an empty list.
pub(crate) fn parse_stanzas(source: &str) -> Vec<Stanza> {
    if source.is_empty() {
        return Vec::new();
    }
    let registry = BigipRegistry::build();
    let otypes = ObjectTypeIndex::build(&registry);
    let line_index = LineIndex::new(source);
    let mut out = Vec::new();
    for block in block_spans(source).filter(|block| block.closed) {
        let Some((module, object_type, identifier)) =
            parse_generic_header(&source[block.header.clone()], &otypes)
        else {
            continue;
        };
        let range = offsets_to_range(source, &line_index, block.header.start, block.range().end);
        out.push(Stanza {
            module,
            object_type,
            identifier,
            range,
        });
    }
    out
}

/// Convert a half-open byte span `[start, end)` to a [`LineRange`].
fn offsets_to_range(source: &str, line_index: &LineIndex, start: usize, end: usize) -> LineRange {
    let start_pos = line_index.position_at_utf16(u32::try_from(start).unwrap_or(u32::MAX), source);
    let end_pos = line_index.position_at_utf16(u32::try_from(end).unwrap_or(u32::MAX), source);
    LineRange {
        start_line: start_pos.line,
        start_character: start_pos.character.get(),
        end_line: end_pos.line,
        end_character: end_pos.character.get(),
    }
}

/// Range spanning every entry in a kind group (earliest start, latest
/// end).
fn span_of(entries: &[(String, LineRange, usize)]) -> LineRange {
    let mut iter = entries.iter().map(|(_, r, _)| *r);
    let first = iter.next().unwrap_or(LineRange {
        start_line: 0,
        start_character: 0,
        end_line: 0,
        end_character: 0,
    });
    iter.fold(first, merge)
}

/// Range spanning every child symbol's range.
fn span_over_children(children: &[DocumentSymbol]) -> LineRange {
    let mut iter = children.iter().map(|c| c.range);
    let first = iter.next().unwrap_or(LineRange {
        start_line: 0,
        start_character: 0,
        end_line: 0,
        end_character: 0,
    });
    iter.fold(first, merge)
}

/// Merge two ranges into one covering both (earlier start, later end).
fn merge(a: LineRange, b: LineRange) -> LineRange {
    let start_before = (a.start_line, a.start_character) <= (b.start_line, b.start_character);
    let end_after = (a.end_line, a.end_character) >= (b.end_line, b.end_character);
    LineRange {
        start_line: if start_before {
            a.start_line
        } else {
            b.start_line
        },
        start_character: if start_before {
            a.start_character
        } else {
            b.start_character
        },
        end_line: if end_after { a.end_line } else { b.end_line },
        end_character: if end_after {
            a.end_character
        } else {
            b.end_character
        },
    }
}

/// BIG-IP-specific code actions for the cursor at `range`'s start.
///
/// A BIG-IP `.conf` is a tree of `module object-type identifier
/// { … }` stanzas (NOT Tcl), so this drives the [`crate::bigip`] stanza
/// parser rather than the Tcl analyser, walks for the stanza whose range
/// covers the cursor line, and emits:
///
/// * **`Rename <full-path>…`** ([`ActionKind::RefactorRewrite`]) for the
///   covering object — a [`ActionCommand`] pointing at the editor's
///   standard `editor.action.rename` flow (its `string_args` carry the
///   document `uri`), so the existing rename UI collects the new name; no
///   pre-baked edit.
/// * **`Rename partition '<name>'…`** when the covering stanza is an
///   `auth partition` — a `tclLsp.renamePartition` command whose
///   `string_args` are `[uri, <bare-partition-name>]`, so the cascade
///   flows through the query engine on accept.  Renames of `/Common` are
///   suppressed (the query engine refuses them — the F5
///   partition-visibility model).  When the caller knows the document
///   `version` the stanza was read from, it travels as the command's one
///   integer argument (`[uri, partition, version]` on the wire), so the
///   deferred rename applies to that exact source or is refused — the
///   identity is the one the action was offered for, not whatever the
///   document holds when the user accepts it.
///
/// Returns an empty vector when the cursor is not inside a parseable
/// stanza or the document is not BIG-IP.  `range`'s start *line* selects
/// the object (keyed on `range.start.line`).
#[must_use]
pub fn bigip_code_actions(
    source: &str,
    range: LspRange,
    uri: &str,
    version: Option<u32>,
) -> Vec<CodeAction> {
    let cursor_line = range.start_line;
    let stanzas = crate::bigip::parse_stanzas(source);

    // The object whose stanza covers the cursor line — first match in
    // source order.  A
    // nameless singleton (empty identifier) has no path to rename, so it
    // is not a rename target.
    let Some(stanza) = stanzas.iter().find(|s| {
        !s.identifier.is_empty()
            && s.range.start_line <= cursor_line
            && cursor_line <= s.range.end_line
    }) else {
        return Vec::new();
    };
    let obj_path = stanza.identifier.as_str();

    let mut actions = Vec::new();

    // Rename-this-object — routes through the editor's standard rename
    // UI (`editor.action.rename`); no pre-baked workspace edit, so the
    // user supplies the real name.
    actions.push(CodeAction {
        title: format!("Rename {obj_path}\u{2026}"),
        edits: Vec::new(),
        kind: ActionKind::RefactorRewrite,
        command: Some(ActionCommand {
            command: "editor.action.rename".to_string(),
            args: Vec::new(),
            string_args: vec![uri.to_string()],
        }),
        data_group_definition: None,
        disabled: None,
    });

    // Partition rename — only on an `auth partition` stanza, and never
    // for `/Common` (the query engine refuses that rename).  The partition
    // is the authored identifier itself, or the one component of an
    // absolute `/<partition>` spelling read by the shared object-path owner;
    // anything else (`//x`, `/a/b`) is not a partition name this action can
    // name, and the query engine still admits or refuses what it is sent.
    if stanza.module == "auth" && stanza.object_type == "partition" {
        let partition = if obj_path.starts_with('/') {
            tcl_bigip::object_names::object_path_partition(obj_path)
                .filter(|partition| partition.len() + 1 == obj_path.len())
        } else {
            Some(obj_path)
        };
        if let Some(partition_short) = partition.filter(|p| !p.is_empty() && *p != "Common") {
            actions.push(CodeAction {
                title: format!("Rename partition '{partition_short}'\u{2026}"),
                edits: Vec::new(),
                kind: ActionKind::RefactorRewrite,
                command: Some(ActionCommand {
                    command: "tclLsp.renamePartition".to_string(),
                    args: version.into_iter().collect(),
                    string_args: vec![uri.to_string(), partition_short.to_string()],
                }),
                data_group_definition: None,
                disabled: None,
            });
        }
    }

    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
auth password-policy {
    lockout-duration 10
}
net self-allow {
    defaults {
        tcp:443
    }
}
sys diags ihealth {
    user admin
}
ltm pool /Common/p1 {
    members {
        1.2.3.4:80 { }
    }
}
ltm rule /Common/r {
    when HTTP_REQUEST {
        log local0. \"$M$mn$9uYx+bTjLD8YSGZA=\"
    }
}
";

    #[test]
    fn a_protocol_uri_is_classified_by_its_decoded_last_segment() {
        assert!(is_bigip_conf_uri("file:///x/bigip.conf"));
        assert!(is_bigip_conf_uri("file:///etc/BIGIP_BASE.CONF"));
        assert!(is_bigip_conf_uri("file:///x/bigip%2Econf"));
        assert!(is_bigip_conf_uri("file:///my%20dir/bigip_gtm.conf"));
        assert!(is_bigip_conf_uri("vscode-vfs://github/org/repo/bigip.conf"));
        assert!(is_bigip_conf_uri("untitled:bigip.conf"));
        // A literal backslash is part of a POSIX name, not a separator.
        assert!(!is_bigip_conf_uri("file:///tmp/a%5Cbigip.conf"));
        assert!(!is_bigip_conf_uri("file:///x/notbigip.conf"));
        assert!(!is_bigip_conf_uri("file:///x/bigip.conf/"));
        assert!(!is_bigip_conf_uri("file:///x/bigip%FF.conf"));
        assert!(!is_bigip_conf_uri("not a uri"));
    }

    #[test]
    fn recognises_canonical_basenames() {
        assert!(is_bigip_conf_name("file:///x/bigip.conf"));
        assert!(is_bigip_conf_name("file:///etc/BIGIP_BASE.CONF"));
        assert!(is_bigip_conf_name("bigip_gtm.conf"));
        assert!(!is_bigip_conf_name("file:///x/app.tcl"));
        assert!(!is_bigip_conf_name("file:///x/notbigip.conf"));
    }

    fn flatten(syms: &[DocumentSymbol], out: &mut Vec<String>) {
        for s in syms {
            out.push(s.name.clone());
            flatten(&s.children, out);
        }
    }

    #[test]
    fn outline_has_only_non_empty_names() {
        let syms = document_symbols(SAMPLE);
        assert!(!syms.is_empty(), "expected a non-empty BIG-IP outline");
        let mut names = Vec::new();
        flatten(&syms, &mut names);
        assert!(
            names.iter().all(|n| !n.is_empty()),
            "empty symbol name in outline: {names:?}"
        );
    }

    #[test]
    fn nameless_singleton_falls_back_to_kind_label() {
        let syms = document_symbols(SAMPLE);
        let mut names = Vec::new();
        flatten(&syms, &mut names);
        // The module folder is named after the module word.
        assert!(names.contains(&"auth".to_owned()), "{names:?}");
        // The nameless `auth password-policy` singleton surfaces by its
        // kind label rather than an empty string.
        assert!(names.contains(&"password-policy".to_owned()), "{names:?}");
    }

    #[test]
    fn named_objects_keep_their_full_path() {
        let syms = document_symbols(SAMPLE);
        let mut names = Vec::new();
        flatten(&syms, &mut names);
        assert!(names.contains(&"/Common/p1".to_owned()), "{names:?}");
        assert!(names.contains(&"/Common/r".to_owned()), "{names:?}");
    }

    #[test]
    fn quoted_header_braces_keep_both_stanzas_and_their_source_ranges() {
        let source = "  ltm pool \"/Common/𐐀{b\" { }\nltm pool /Common/second {\n  # ignored }\n}\nltm pool /Common/wip {é";
        let symbols = document_symbols(source);
        let leaves = &symbols[0].children[0].children;
        assert_eq!(leaves.len(), 3);
        assert_eq!(leaves[0].name, "/Common/𐐀{b");
        assert_eq!(leaves[0].range.start_character, 2);
        assert_eq!(
            leaves[0].range.end_character,
            u32::try_from(source.lines().next().unwrap().encode_utf16().count()).unwrap()
        );
        assert_eq!(leaves[1].name, "/Common/second");
        assert_eq!(
            (leaves[1].range.start_line, leaves[1].range.end_line),
            (1, 3)
        );
        assert_eq!(leaves[2].name, "/Common/wip");
        let range = |line| LspRange {
            start_line: line,
            end_line: line,
            start_character: 0,
            end_character: 0,
        };
        assert!(
            bigip_code_actions(source, range(1), "file:///bigip.conf", None)
                .iter()
                .any(|a| a.title.contains("/Common/second"))
        );
        assert_eq!(
            bigip_code_actions(source, range(4), "file:///bigip.conf", None),
            [] as [CodeAction; 0]
        );
    }

    #[test]
    fn empty_source_yields_no_symbols() {
        assert_eq!(
            document_symbols(""),
            [] as [tcl_lsp_core::document_symbols::DocumentSymbol; 0]
        );
    }
}
