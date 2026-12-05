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

//! Moved from `tcl-compiler/src/command_binding/scalar_body_alpha.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

fn receipt(
    source: &str,
    profile: &str,
    proposed: &[u8],
) -> Option<tcl_binding::command_binding::OriginalScalarBodyAlphaRename> {
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
    let declaration = analysis.original_procedure_declarations().next()?;
    let owner = tcl_registry::model::ingress::static_context_for(profile);
    analysis.original_scalar_body_alpha_rename(declaration, proposed, owner.commands().facts())
}

#[test]
fn original_local_store_alpha_requires_current_scalar_store_and_return_owners() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "proc p {} {set longVariable VALUE; return $longVariable}";
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
        let declaration = analysis.original_procedure_declarations().next().unwrap();
        let registry = analysis.resolved_registry().unwrap();
        let receipt = analysis
            .original_local_store_alpha_rename(declaration, b"a", registry)
            .expect("closed actual scalar local store/read equivalence");
        assert_eq!(
            receipt.selected_symbol().rename_tail(),
            Some(b"longVariable".as_slice())
        );
        assert_eq!(receipt.new_native_tail(), b"a");
        assert!(
            analysis
                .original_fixed_scalar_body_alpha_rename(declaration, b"a", registry)
                .is_none()
        );
        for source in [
            "proc p {} {set longVariable [missing]; return $longVariable}",
            "proc p {} {set longVariable VALUE; return $longVariable(key)}",
            "proc p {} {set longVariable VALUE; puts $longVariable}",
            "proc p {} {set longVariable VALUE; return prefix$longVariable}",
            "proc p {} {set longVariable VALUE; return $longVariable}\ninfo body p",
            "proc p {} {set longVariable VALUE; return $longVariable}\ntrace add execution p enter callback",
        ] {
            let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
            let declaration = analysis.original_procedure_declarations().next().unwrap();
            assert!(
                analysis
                    .original_local_store_alpha_rename(declaration, b"a", registry)
                    .is_none(),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn original_fixed_formal_alpha_keeps_complete_topology_and_observer_refusals() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let source = "proc p {unused original} {return $original}";
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
        let declaration = analysis.original_procedure_declarations().next().unwrap();
        let owner = tcl_registry::model::ingress::static_context_for(profile);
        assert!(
            analysis
                .original_scalar_body_alpha_rename(declaration, b"x", owner.commands().facts())
                .is_none()
        );
        let receipt = analysis
            .original_fixed_scalar_body_alpha_rename(declaration, b"x", owner.commands().facts())
            .unwrap();
        assert_eq!(
            receipt.selected_symbol().rename_tail(),
            Some(b"original".as_slice())
        );
        assert_eq!(receipt.new_native_tail(), b"x");
        assert!(
            analysis
                .original_fixed_scalar_body_alpha_rename(
                    declaration,
                    b"unused",
                    owner.commands().facts()
                )
                .is_none()
        );
        for source in [
            "proc p {original original} {return $original}",
            "proc p {unused args} {return $args}",
            "proc p {unused {original DEFAULT}} {return $original}",
            "proc p {unused original} {return [info locals]}",
            "proc p {unused original} {set other $original; return $other}",
            "proc p {unused original} {return $original}\ninfo args p",
            "proc p {unused original} {return $original}\ntrace add execution p enter callback",
        ] {
            let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, profile);
            let declaration = analysis.original_procedure_declarations().next().unwrap();
            assert!(
                analysis
                    .original_fixed_scalar_body_alpha_rename(
                        declaration,
                        b"x",
                        owner.commands().facts()
                    )
                    .is_none(),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
// Implementation contract: naming.variable.scalar-formal-body-alpha-equivalence
// docs/design/analysis/name-resolution-proofs/scalar-formal-body-alpha-equivalence.md
fn original_scalar_body_alpha_declines_observers_introspection_and_changed_topology() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        for source in [
            "proc p {original} {return [info locals]}",
            "proc p {original} {return prefix$original}",
            "proc p {original} {return $original(k)}",
            "proc p {original} {set other $original; return $other}",
            "proc p {{original DEFAULT}} {return $original}",
            "proc p {args} {return $args}",
            "proc p {original other} {return $original}",
            "proc p {original} {return $original}\ninfo args p",
            "proc p {original} {return $original}\ntrace add execution p enter callback",
            "rename return gone\nproc p {original} {return $original}",
        ] {
            assert!(
                receipt(source, profile, b"x").is_none(),
                "{profile}: {source}"
            );
        }
        for proposed in [b"::qualified".as_slice(), b"x(k)", b"", b"x::y", b"args"] {
            assert!(receipt("proc p {original} {return $original}", profile, proposed).is_none());
        }
    }
    assert!(receipt("proc p {&original} {return $original}", "jimtcl", b"x").is_none());
    assert!(receipt("proc p {original} {return $original}", "jimtcl", b"&x").is_none());
}

#[test]
// Implementation contract: naming.variable.scalar-formal-body-alpha-equivalence
// docs/design/analysis/name-resolution-proofs/scalar-formal-body-alpha-equivalence.md
fn original_scalar_body_alpha_preserves_frame_argv_and_whole_object_return() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let source = "proc p {original} {return $original}";
        let proof = receipt(source, profile, b"x")
            .unwrap_or_else(|| panic!("closed scalar body proof missing for {profile}"));
        assert_eq!(proof.new_native_tail(), b"x");
        assert_eq!(
            proof.selected_symbol().rename_tail(),
            Some(b"original".as_slice())
        );
        let owner = tcl_registry::model::ingress::static_context_for(profile);
        assert!(proof.matches_registry(owner.commands().facts()));
    }
}
