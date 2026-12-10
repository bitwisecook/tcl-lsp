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

//! Extract iApp presentation-variable references from implementation Tcl.
//!
//! In iApp templates a presentation field declared as `section.field` in
//! APL becomes `$::section__field` in the implementation Tcl. This module
//! extracts those references so they can be cross-validated against the
//! presentation model (see [`super::iapp_diagnostics`]).

use tcl_lexer::{LexerConfig, LineIndex};

use crate::range::Range;

/// A reference to an iApp presentation variable in implementation Tcl.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IappVarRef {
    /// The Tcl global name, e.g. `"::basic__addr"`.
    pub tcl_name: String,
    /// The APL qualified name, e.g. `"basic.addr"`.
    pub apl_name: String,
    /// Source range of the reference.
    pub range: Range,
}

/// Extract iApp presentation-variable references (`::section__field`)
/// from Tcl `source`. Plain `$::var` references without an `__` separator
/// are not iApp variables and are dropped.
#[must_use]
pub fn extract_iapp_var_refs(source: &str) -> Vec<IappVarRef> {
    let config = LexerConfig::for_dialect("f5-iapps");
    let line_index = LineIndex::new(source);
    let mut refs: Vec<IappVarRef> = Vec::new();
    let mut at = 0;
    while let Some(offset) = source[at..].find('$') {
        let dollar = at + offset;
        at = dollar + 1;
        let Some(extent) = tcl_lexer::var_ref_extent(source.as_bytes(), dollar, config) else {
            continue;
        };
        // A braced `${::a__b(0)}` names its element inside the braces.
        let name = extent.name_in(source);
        let base = tcl_syntax::naming::split_element_ref(name).map_or(name, |(array, _)| array);
        let Some(var_body) = base.strip_prefix("::").filter(|body| is_iapp_name(body)) else {
            continue;
        };
        refs.push(IappVarRef {
            tcl_name: format!("::{var_body}"),
            apl_name: var_body.replace("__", "."),
            range: Range::from_offsets(source, &line_index, dollar, extent.end.saturating_sub(1)),
        });
        at = extent.end.max(at);
    }
    refs
}

/// A global presentation-variable name: an identifier with at least one
/// `__` section separator.
fn is_iapp_name(body: &str) -> bool {
    body.contains("__")
        && body.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_braced_and_unbraced() {
        let src = "set a $::basic__addr\nset b ${::ssl__members__port}";
        let refs = extract_iapp_var_refs(src);
        let names: Vec<&str> = refs.iter().map(|r| r.apl_name.as_str()).collect();
        assert_eq!(names, vec!["basic.addr", "ssl.members.port"]);
        assert_eq!(refs[0].tcl_name, "::basic__addr");
    }

    #[test]
    fn drops_plain_non_iapp_vars() {
        // No `__` separator — not an iApp reference.
        assert!(extract_iapp_var_refs("set x $::tcl_version").is_empty());
    }

    #[test]
    fn braced_element_reads_its_array() {
        let refs = extract_iapp_var_refs("set v ${::pool__members(0)}");
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].apl_name, "pool.members");
    }

    #[test]
    fn ignores_array_index() {
        let refs = extract_iapp_var_refs("set v $::pool__members(0)");
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].apl_name, "pool.members");
    }
}
