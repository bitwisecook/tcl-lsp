// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: AGPL-3.0-or-later

#[path = "../../../tcl-lsp-db/tests/common/mod.rs"]
mod progress;
#[path = "registry.rs"]
mod registry;

pub use progress::Progress;
pub use registry::install_surfaces;
