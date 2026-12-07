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

//! Typed BIG-IP source-address-translation mode value.

use std::fmt;

/// The variant of a [`SnatMode`].
///
/// [`SnatModeKind::as_str`] returns the canonical string literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnatModeKind {
    /// SNAT disabled (`type none`).
    None,
    /// Auto-selected self-IP (`type automap`).
    Automap,
    /// Named SNAT pool (`type snat` + `pool <full-path>`).
    Snat,
    /// Reserved address-list variant.
    AddressList,
}

impl SnatModeKind {
    /// The canonical string literal for this kind.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            SnatModeKind::None => "none",
            SnatModeKind::Automap => "automap",
            SnatModeKind::Snat => "snat",
            SnatModeKind::AddressList => "address-list",
        }
    }
}

/// A parsed source-address-translation mode.
///
/// `raw` preserves the original brace-body text so a no-op round trip
/// doesn't change spacing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SnatMode {
    /// The mode variant.
    pub kind: SnatModeKind,
    /// SNAT pool reference (for the `snat` kind).
    pub pool_path: String,
    /// Address list (for the `address-list` kind).
    pub addresses: Vec<String>,
    /// Original body text (stripped).
    pub raw: String,
}

impl Default for SnatMode {
    fn default() -> Self {
        Self {
            kind: SnatModeKind::None,
            pool_path: String::new(),
            addresses: Vec::new(),
            raw: String::new(),
        }
    }
}

impl SnatMode {
    /// Parse a `source-address-translation` body, with or without the
    /// surrounding braces. Returns `None` for empty input or a malformed
    /// `type snat` clause without a pool.
    #[must_use]
    pub fn try_parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let (kind, pool) = Self::parse_fields(trimmed)?;
        Some(Self {
            kind,
            pool_path: pool.to_owned(),
            addresses: Vec::new(),
            raw: trimmed.to_owned(),
        })
    }

    /// Borrow the named pool from a valid SNAT pool block.
    pub(crate) fn pool_reference(text: &str) -> Option<&str> {
        let (kind, pool) = Self::parse_fields(text.trim())?;
        (kind == SnatModeKind::Snat).then_some(pool)
    }

    fn parse_fields(body: &str) -> Option<(SnatModeKind, &str)> {
        let body = body.strip_prefix('{').unwrap_or(body);
        let body = body.strip_suffix('}').unwrap_or(body);
        let mut tokens = body.split_whitespace().peekable();
        tokens.peek()?;

        let mut kind = SnatModeKind::None;
        let mut pool = "";
        while let Some(token) = tokens.next() {
            match token {
                "type" => {
                    let Some(mode) = tokens.next() else {
                        break;
                    };
                    kind = match mode {
                        "none" => SnatModeKind::None,
                        "automap" => SnatModeKind::Automap,
                        "snat" => SnatModeKind::Snat,
                        _ => return None,
                    };
                }
                "pool" => {
                    let Some(path) = tokens.next() else {
                        break;
                    };
                    pool = path;
                }
                _ => {}
            }
        }
        if kind == SnatModeKind::Snat && pool.is_empty() {
            return None;
        }
        Some((kind, pool))
    }

    /// `true` for the `none` kind.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.kind == SnatModeKind::None
    }

    /// `true` for the `automap` kind.
    #[must_use]
    pub fn is_automap(&self) -> bool {
        self.kind == SnatModeKind::Automap
    }

    /// `true` for the `snat` kind.
    #[must_use]
    pub fn is_snat(&self) -> bool {
        self.kind == SnatModeKind::Snat
    }

    /// Return the full-paths this mode references (the SNAT pool, for
    /// `snat`). Empty otherwise.
    #[must_use]
    pub fn references(&self) -> Vec<String> {
        if self.kind == SnatModeKind::Snat && !self.pool_path.is_empty() {
            return vec![self.pool_path.clone()];
        }
        Vec::new()
    }
}

impl fmt::Display for SnatMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.raw.is_empty() {
            return f.write_str(&self.raw);
        }
        match self.kind {
            SnatModeKind::None => f.write_str("{ type none }"),
            SnatModeKind::Automap => f.write_str("{ type automap }"),
            SnatModeKind::Snat => write!(f, "{{ type snat pool {} }}", self.pool_path),
            SnatModeKind::AddressList => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_forms() {
        let m = SnatMode::try_parse("type none").unwrap();
        assert!(m.is_none());
        let m = SnatMode::try_parse("{ type automap }").unwrap();
        assert!(m.is_automap());
        assert_eq!(m.to_string(), "{ type automap }");
        let m = SnatMode::try_parse("type snat pool /Common/snatpool_a").unwrap();
        assert!(m.is_snat());
        assert_eq!(m.pool_path, "/Common/snatpool_a");
        assert_eq!(m.references(), vec!["/Common/snatpool_a".to_owned()]);
    }

    #[test]
    fn structured_render() {
        let m = SnatMode {
            kind: SnatModeKind::Snat,
            pool_path: "/Common/p".to_owned(),
            ..Default::default()
        };
        assert_eq!(m.to_string(), "{ type snat pool /Common/p }");
        let m = SnatMode::default();
        assert_eq!(m.to_string(), "{ type none }");
    }

    #[test]
    fn rejects_bad() {
        assert!(SnatMode::try_parse("").is_none());
        assert!(SnatMode::try_parse("type snat").is_none());
        assert!(SnatMode::try_parse("type bogus").is_none());
    }
}
