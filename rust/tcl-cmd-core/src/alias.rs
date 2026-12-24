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

//! The interpreter-wide alias table keyed by exact Tcl registration tokens.

use std::collections::HashMap;

use crate::namespace::TclStringHashOrder;

/// Arguments for the top-level `interp alias` usage message.
#[must_use]
pub const fn interp_alias_usage(version: tcl_dialect::TclVersion) -> &'static str {
    match version {
        tcl_dialect::TclVersion::V8_4 | tcl_dialect::TclVersion::V8_5 => {
            "interp alias slavePath slaveCmd ?masterPath masterCmd? ?args ..?"
        }
        tcl_dialect::TclVersion::V8_6 => {
            "interp alias slavePath slaveCmd ?masterPath masterCmd? ?arg ...?"
        }
        tcl_dialect::TclVersion::V9_0 | tcl_dialect::TclVersion::V9_1 => {
            "interp alias childPath childCmd ?parentPath parentCmd? ?arg ...?"
        }
    }
}

/// Arguments for the child command's `alias` usage message.
#[must_use]
pub const fn child_alias_usage(version: tcl_dialect::TclVersion) -> &'static str {
    match version {
        tcl_dialect::TclVersion::V8_4 | tcl_dialect::TclVersion::V8_5 => {
            " alias aliasName ?targetName? ?args..?"
        }
        _ => " alias aliasName ?targetName? ?arg ...?",
    }
}

/// Alias registration survives command rename and visibility moves. The
/// interpreter's command generation identifies which registration retires.
#[derive(Debug)]
pub struct AliasTokens<P> {
    by_token: HashMap<Vec<u8>, (u64, P)>,
    by_generation: HashMap<u64, Vec<u8>>,
    order: TclStringHashOrder,
}

impl<P> Default for AliasTokens<P> {
    fn default() -> Self {
        Self {
            by_token: HashMap::new(),
            by_generation: HashMap::new(),
            order: TclStringHashOrder::default(),
        }
    }
}

impl<P> AliasTokens<P> {
    /// Attach an alias to a live command token and return its public spelling.
    /// Tcl 8.4 retires any competing alias before calling this step. In later
    /// releases the existing alias keeps its token and the newcomer prepends
    /// separators until it finds a free token.
    pub fn record(&mut self, written: &[u8], generation: u64, prefix: P) -> Vec<u8> {
        let mut token = written.to_vec();
        while self.by_token.contains_key(&token) {
            token.splice(..0, *b"::");
        }
        self.order.insert(&token);
        self.by_generation.insert(generation, token.clone());
        self.by_token.insert(token.clone(), (generation, prefix));
        token
    }

    /// Retire the alias attached to this command generation.
    pub fn retire(&mut self, generation: u64) {
        if let Some(token) = self.by_generation.remove(&generation) {
            self.by_token.remove(&token);
            self.order.remove(&token);
        }
    }

    /// The command generation of every alias.
    pub fn generations(&self) -> impl Iterator<Item = u64> {
        self.by_generation.keys().copied()
    }

    /// Look up the alias by its registration token.
    #[must_use]
    pub fn get(&self, token: &[u8]) -> Option<(u64, &P)> {
        self.by_token
            .get(token)
            .map(|(generation, prefix)| (*generation, prefix))
    }

    /// List the live tokens in Tcl's string-hash enumeration order.
    #[must_use]
    pub fn tokens(&self) -> Vec<&[u8]> {
        self.order.keys()
    }
}
