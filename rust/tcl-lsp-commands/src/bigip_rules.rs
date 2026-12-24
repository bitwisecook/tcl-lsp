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

//! Read and rewrite iRule stanzas embedded in BIG-IP configurations.

use std::ops::Range;

use bigip_conf::rule_extract::{self, EmbeddedRule};
use serde_json::Value;

/// All embedded rules in the supplied document snapshot.
#[must_use]
pub fn list_rules(source: &str, uri: &str, version: Option<i32>) -> Value {
    Value::Array(
        rule_extract::find_embedded_rules(source)
            .iter()
            .map(|rule| rule_info(rule, uri, version))
            .collect(),
    )
}

/// The embedded rule at a byte offset in the supplied document snapshot.
#[must_use]
pub fn extract_rule(source: &str, offset: usize, uri: &str, version: Option<i32>) -> Option<Value> {
    rule_extract::find_rule_at_offset(source, offset).map(|rule| rule_info(&rule, uri, version))
}

/// A checked rule body replacement in the supplied source.
pub struct RuleBodyEdit {
    pub body_range: Range<usize>,
    updated_rule: EmbeddedRule,
}

impl RuleBodyEdit {
    /// The updated receipt for an edit the client has applied.
    #[must_use]
    pub fn receipt(&self, uri: &str) -> Value {
        rule_info(&self.updated_rule, uri, None)
    }
}

/// Why a receipt-based write could not be prepared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleBodyEditError {
    Stale,
    InvalidBody,
}

/// Rejoin the original receipt to its stanza and verify the proposed
/// replacement parses back as that stanza before returning an edit.
pub fn prepare_rule_body_edit(
    source: &str,
    header: &str,
    full_path: &str,
    original: &str,
    new_body: &str,
) -> Result<RuleBodyEdit, RuleBodyEditError> {
    let rule = rejoin_rule(source, header, full_path, original).ok_or(RuleBodyEditError::Stale)?;
    let updated = rule_extract::replace_rule_body(source, &rule, new_body);
    let after = rejoin_rule(&updated, header, full_path, new_body)
        .filter(|after| after.body_start_offset == rule.body_start_offset)
        .ok_or(RuleBodyEditError::InvalidBody)?;
    Ok(RuleBodyEdit {
        body_range: rule.body_start_offset..rule.body_end_offset,
        updated_rule: after,
    })
}

/// One `ltm rule` / `gtm rule` stanza, as the editors model it.
///
/// The offsets are byte offsets into the configuration document as the
/// server read it at `documentVersion` (null when the server holds no
/// client version). The whole object is the receipt a client returns to
/// `tcl-lsp.writeRuleBack`: the write rejoins the stanza by its header,
/// path and original body there, so the client never does offset
/// arithmetic of its own.
fn rule_info(rule: &EmbeddedRule, uri: &str, version: Option<i32>) -> serde_json::Value {
    serde_json::json!({
        "name": rule.name,
        "fullPath": rule.full_path,
        "header": rule.header,
        "body": rule.body,
        "bodyStartOffset": rule.body_start_offset,
        "bodyEndOffset": rule.body_end_offset,
        "uri": uri,
        "documentVersion": version,
        "blockStartLine": rule.range.start.line,
    })
}

/// The one rule stanza in `source` with this header and path whose body
/// is still `body`; `None` when there is not exactly one.
fn rejoin_rule(source: &str, header: &str, full_path: &str, body: &str) -> Option<EmbeddedRule> {
    let mut matching = rule_extract::find_embedded_rules(source)
        .into_iter()
        .filter(|rule| rule.header == header && rule.full_path == full_path);
    let rule = matching.next()?;
    (matching.next().is_none() && rule.body == body).then_some(rule)
}
