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

//! The process's `TCL_*` environment, read once.
//!
//! Diagnostic trace switches are consulted on hot analysis paths; a libc
//! `getenv` per query (a lock and a scan of `environ`) was a measurable share
//! of analysis time. Nothing in the process sets these variables after start.

use std::collections::HashMap;
use std::env::VarError;
use std::ffi::OsString;
use std::sync::OnceLock;

#[derive(Default)]
struct TraceEnvironment {
    variables: HashMap<OsString, OsString>,
    source_phases: bool,
    deferred_writes_any: bool,
    coarse_source: bool,
}

fn snapshot() -> &'static TraceEnvironment {
    static SNAPSHOT: OnceLock<TraceEnvironment> = OnceLock::new();
    SNAPSHOT.get_or_init(|| {
        // `vars_os` panics where the platform has no environment
        // (`wasm32-unknown-unknown`); there, as with `var_os`, nothing is set.
        if cfg!(all(target_family = "wasm", target_os = "unknown")) {
            return TraceEnvironment::default();
        }
        let variables: HashMap<_, _> = std::env::vars_os()
            .filter(|(name, _)| name.as_encoded_bytes().starts_with(b"TCL"))
            .collect();
        let source_phases =
            variables.contains_key(std::ffi::OsStr::new("TCL_LSP_TRACE_SOURCE_PHASES"));
        let deferred_writes_any =
            variables.contains_key(std::ffi::OsStr::new("TCL_LSP_TRACE_DEFERRED_WRITES_ANY"));
        TraceEnvironment {
            variables,
            source_phases,
            deferred_writes_any,
            // Use the platform's lookup semantics, including Windows key casing.
            coarse_source: std::env::var("TCL_LSP_TRACE_COARSE_SOURCE").as_deref() == Ok("1"),
        }
    })
}

/// Whether source phase timing is enabled in the start-up environment.
#[must_use]
pub fn source_phase_tracing() -> bool {
    snapshot().source_phases
}

/// Whether deferred-write metadata tracing is enabled in the start-up environment.
#[must_use]
pub fn deferred_writes_any_tracing() -> bool {
    snapshot().deferred_writes_any
}

/// Whether runtime coarse source tracing is enabled in the start-up environment.
#[must_use]
pub fn coarse_source_tracing() -> bool {
    snapshot().coarse_source
}

/// [`std::env::var_os`] for a `TCL*` variable, from the start-up snapshot.
#[must_use]
pub fn var_os(name: &str) -> Option<OsString> {
    snapshot()
        .variables
        .get(std::ffi::OsStr::new(name))
        .cloned()
}

/// [`std::env::var`] for a `TCL*` variable, from the start-up snapshot.
///
/// # Errors
/// [`VarError::NotPresent`] when unset, [`VarError::NotUnicode`] when the
/// value is not Unicode.
pub fn var(name: &str) -> Result<String, VarError> {
    match var_os(name) {
        Some(value) => value.into_string().map_err(VarError::NotUnicode),
        None => Err(VarError::NotPresent),
    }
}
