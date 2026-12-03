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
use tcl_lexer::LexerConfig;
use tcl_names::namespace::SignatureNamespaceScope;

#[test]
fn original_hosted_standalone_scan_retains_symbolic_metadata_and_nested_bom_purpose() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Actual hosted source descriptors and configured Document geometry only,
    // without a host execution, Native naming provider or logical F5 simulation.
    let source = r"namespace eval n\u03bb {proc visible {} {}; if 1 {proc nested {} {}}}";
    for environment in ["f5-irules", "f5-iapps", "f5-tmsh"] {
        let actual = tcl_registry::model::ingress::resolve_known_environment(environment).unwrap();
        let owner = actual.default_context_registry();
        let registry = owner.commands();
        let profile = registry.profile().unwrap();
        let config = LexerConfig {
            strict_quoting: true,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            ..LexerConfig::for_file_grammar(profile.grammar)
        };
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        assert!(dialect.authored_f5_tcl84_core().is_some());
        assert!(dialect.authored_name_policy().is_none());
        let scan = tcl_compiler::signature_scan::extract_signatures_with_config(
            source,
            config,
            registry.facts(),
        );
        for name in ["::nλ::visible", "::nλ::nested"] {
            let procedure = &scan.procs[name];
            assert!(procedure.source_name.is_none());
            assert_eq!(
                procedure.body_namespace,
                SignatureNamespaceScope::Symbolic("::nλ".to_owned())
            );
        }
        assert!(
            scan.command_invocations
                .iter()
                .all(|call| call.original_name_input.is_none())
        );
        let bom = "\u{feff}proc visible {} {}\nif 1 {\u{feff}proc hidden {} {}}\nif 1 {proc nested {} {}}";
        let scan = tcl_compiler::signature_scan::extract_signatures(bom, registry.facts());
        assert_eq!(
            scan.procs.contains_key("::visible"),
            profile.grammar.script_skips_leading_bom
        );
        assert!(!scan.procs.contains_key("::hidden"));
        assert!(scan.procs.contains_key("::nested"));
    }
}
