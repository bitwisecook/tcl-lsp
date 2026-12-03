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

//! Moved from `tcl-compiler/src/signature_scan/handlers.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_lexer::Span;

/// The consumed leading option word *is* `-force`, read from the
/// registry's own `IMPORT_OPTIONS` + `max_leading_option_words` rather
/// than matched by name.
#[test]
fn handle_namespace_import_records_the_force_flag() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace import -force ::foo::*",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.namespace_imports.len(), 1);
    assert!(result.namespace_imports[0].forced);

    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace import ::foo::*",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.namespace_imports.len(), 1);
    assert!(!result.namespace_imports[0].forced);
}

/// `namespace forget` in both pattern shapes `Tcl_ForgetImport` accepts.
#[test]
fn handle_namespace_forget_records_both_pattern_shapes() {
    crate::install_surfaces();
    // Qualified: names the source namespace.
    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace eval ::dst {namespace forget ::src::p}",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.namespace_forgets.len(), 1);
    let fgt = &result.namespace_forgets[0];
    assert_eq!(fgt.ns, "::dst");
    assert_eq!(fgt.source_ns.as_deref(), Some("::src"));
    assert_eq!(fgt.pattern, "p");

    // Simple: matches this namespace's own imported names, any origin.
    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace eval ::dst {namespace forget p*}",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.namespace_forgets.len(), 1);
    assert!(result.namespace_forgets[0].source_ns.is_none());
    assert_eq!(result.namespace_forgets[0].pattern, "p*");
}

/// A dynamic forget pattern is skipped rather than guessed at: revoking
/// an alias on a guess would silently drop real references.
#[test]
fn handle_namespace_forget_skips_dynamic_patterns() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "namespace forget ${ns}::*",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(
        result.namespace_forgets,
        [] as [tcl_compiler::signature_scan::types::SignatureNamespaceForget; 0]
    );
}

#[test]
fn handle_package_with_version() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "package require Tcl 8.6",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.package_requires.len(), 1);
    let req = &result.package_requires[0];
    assert_eq!(req.name, "Tcl");
    assert_eq!(req.version.as_deref(), Some("8.6"));
    assert_eq!(req.range, Span::new(16, 19));
    assert!(!req.conditional);
    // TN — no `-exact` word, so the version stays the *ranged*
    // requirement `8.6`, which 8.6.14 satisfies.
    assert!(!req.exact);
}

#[test]
fn handle_package_without_version() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "catch {package require Tcl}",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.package_requires.len(), 1);
    let req = &result.package_requires[0];
    assert_eq!(req.name, "Tcl");
    assert!(req.version.is_none());
    assert!(req.conditional);
    assert!(!req.exact);
}

#[test]
fn handle_package_with_exact_flag() {
    crate::install_surfaces();
    let result = tcl_compiler::signature_scan::extract_signatures(
        "package require -exact Tcl 8.6",
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts(),
    );
    assert_eq!(result.package_requires.len(), 1);
    let req = &result.package_requires[0];
    assert_eq!(req.name, "Tcl");
    assert_eq!(req.version.as_deref(), Some("8.6"));
    assert_eq!(req.range, Span::new(23, 26));
    // TP — the flag is recorded, not dropped: without it the resolver
    // reads `8.6` as `[8.6, 9)` and can pick 8.6.14.
    assert!(req.exact);
}
