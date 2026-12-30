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

//! Portable Tcl command logic, written once and run by every Rust runtime.
//!
//! Because the two runtimes have **opposite command ABIs** — the bytecode VM's
//! builtins return `Completion<Value>` (argv name-stripped), the WASM runtime's
//! set the result on the interp and return a bare `Code` (argv name-included) —
//! this crate does **not** export "command bodies". It exports **pure logic
//! helpers** generic over [`tcl_syntax::value::ValueOps`] that take
//! already-sliced arguments and return [`Result<V, CmdError>`](CmdError). Each
//! runtime keeps a thin per-command adapter that slices argv to its base, calls
//! the helper, and maps the result onto its protocol.
//!
//! The helpers never name a runtime `Completion`/`Code` or touch an interp, so
//! the crate depends only on `tcl-syntax` (the value seam + parse grammars),
//! `tcl-dialect` (the version/profile seam), `tcl-platform` (the
//! host-capability seam) and the light `tcl-runtime-api` (storage and
//! introspection role traits) — never on `tcl-bytecode` or a concrete runtime.
//!
//! Module layout is **by concern**: pure value→value families flat at the top
//! ([`string`], [`path`], …), platform-backed families under [`platform`].

pub mod array;
pub mod base32;
pub mod binary;
pub mod case;
pub mod channel;
pub mod clock;
pub mod dict;
pub mod encoding;
pub mod ensemble;
pub mod error;
pub mod event;
pub mod file_change;
pub mod file_info;
pub mod file_usage;
pub mod filesystem_glob;
pub mod format;
pub mod frame;
pub mod index;
pub mod info;
pub mod interp;
pub mod interp_limit;
pub mod irules;
pub mod list;
pub mod list_math;
pub mod literal_value;
pub mod lsearch;
pub mod lseq;
pub mod lsort;
pub mod mathop;
pub mod namespace;
pub mod native_append;
pub mod native_boolean_truth;
pub mod native_cat;
pub mod native_command_retirement;
pub mod native_dictionary;
pub mod native_each_loop;
pub mod native_frame_error;
pub mod native_increment;
pub mod native_info_level;
pub mod native_jim_index;
pub mod native_jim_lsearch;
pub mod native_jim_switch;
pub mod native_list_index;
pub mod native_list_numeric;
pub mod native_list_storage;
pub mod native_numeric;
pub mod native_option_index;
pub mod native_return_merge;
pub mod partial_value;
pub mod path;
pub mod platform;
pub mod prefix;
pub mod regex;
pub mod registry;
pub mod representation;
pub mod return_options;
pub mod scan;
pub mod sort;
pub mod string;
pub mod string_is;
pub mod switch;
pub mod timerate;
pub mod trace;
pub mod unicode;
pub mod usage;
pub mod value_size;
pub mod var;

pub use error::{CmdError, CmdErrorCodeUpdate, CmdErrorDetails, ResolvedCmdErrorCodeUpdate};
/// Original array search handlers, caches and persistent cursor matching.
pub mod native_array_search;

/// Original TclOO declared-variable mapping stages and embedding role adapters.
pub mod native_oo_variable_mapping;
