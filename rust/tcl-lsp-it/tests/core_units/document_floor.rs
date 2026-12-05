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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_model::document_floor::DocumentFloor;

#[test]
fn original_package_advice_keeps_actual_context_and_original_requirement_units() {
    super::install_surfaces();
    // Implementation contract: naming.core.original-package-completion-advice
    // docs/design/analysis/name-resolution-proofs/original-package-completion-advice.md
    let source = "package require Tk 8.7\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    let profile = tcl_dialect::DialectProfile::find("f5-irules").unwrap();
    let registry = analysis.resolved_registry().unwrap();
    let spec = registry.get("entry").unwrap();
    assert!(analysis.package_requires[0].original_name.is_some());
    assert_ne!(
        analysis.package_requires[0].original_requirements,
        [] as [std::option::Option<tcl_binding::signature_scan::scope::SignatureSourceNameInput>;
            0]
    );
    assert_eq!(
        DocumentFloor::new(&analysis, profile).for_spec(spec),
        Some("8.7")
    );
    analysis.package_requires[0].name = "Other".to_owned();
    analysis.package_requires[0].version = Some("99".to_owned());
    analysis.package_requires[0].requirements = vec!["99".to_owned()];
    let registry = analysis.resolved_registry().unwrap();
    let spec = registry.get("entry").unwrap();
    let advice = DocumentFloor::new(&analysis, profile);
    assert_eq!(advice.for_spec(spec), Some("8.7"));
}

#[test]
fn original_package_advice_preserves_alternative_floor_and_conditional_bounds() {
    super::install_surfaces();
    // Implementation contract: naming.core.original-package-completion-advice
    // docs/design/analysis/name-resolution-proofs/original-package-completion-advice.md
    let source = "package require Tk 9.1 8.7\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    let profile = tcl_dialect::DialectProfile::find("tcl9.1").unwrap();
    let spec = analysis.resolved_registry().unwrap().get("entry").unwrap();
    assert_eq!(analysis.package_requires[0].original_requirements.len(), 2);
    assert_eq!(
        DocumentFloor::new(&analysis, profile).for_spec(spec),
        Some("8.7")
    );
    analysis.package_requires[0].conditional = true;
    let spec = analysis.resolved_registry().unwrap().get("entry").unwrap();
    let advice = DocumentFloor::new(&analysis, profile);
    assert_eq!(advice.for_spec(spec), Some("8.6"));
}
