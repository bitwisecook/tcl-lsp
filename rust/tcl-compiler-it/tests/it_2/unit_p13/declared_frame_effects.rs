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

//! Moved from `tcl-compiler/src/declared_frame_effects.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::declared_frame_effects::*;
use tcl_dialect::model::Provenance;
use tcl_registry::model::DeclaredSurface;
use tcl_registry::model::{DeclaredCommand, DeclaredFrameEffect};

fn stated(name: &str) -> DeclaredCommand {
    DeclaredCommand::new(name.to_owned(), Vec::new(), Provenance::Document).with_frame_effect(
        DeclaredFrameEffect::Stated(Some(DeclaredFrameEffect::CALLER)),
    )
}

#[test]
fn selected_declaration_coordinates_preserve_literal_geometry_and_withdraw_collisions() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut declared = DeclaredSurface::new();
    for label in [
        "",
        "NAME::",
        "NAME:::member",
        "::::NAME",
        ":NAME",
        "collision",
        "::collision",
    ] {
        declared.declare(stated(label));
    }
    let effects = collect_declared_frame_effects(registry, Some(&declared));
    for label in ["", "NAME::", "NAME:::member", "::::NAME", ":NAME"] {
        assert_eq!(
            declared_frame_effect_for_metadata(&effects, label),
            Some(DeclaredFrameEffect::CALLER)
        );
    }
    for label in [
        "NAME",
        "NAME::member",
        "::NAME",
        "collision",
        "::collision",
        "missing",
    ] {
        assert_eq!(declared_frame_effect_for_metadata(&effects, label), None);
    }
    assert_eq!(effects.len(), 5);
}

#[test]
fn unstated_colliding_declaration_and_selected_registry_command_withdraw_assistance() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut declared = DeclaredSurface::new();
    declared.declare(stated("expr"));
    declared.declare(stated("::expr"));
    declared.declare(stated("candidate"));
    declared.declare(DeclaredCommand::new(
        "::candidate".to_owned(),
        Vec::new(),
        Provenance::Document,
    ));
    declared.declare(DeclaredCommand::new(
        "unstated".to_owned(),
        Vec::new(),
        Provenance::Document,
    ));
    declared.declare(
        DeclaredCommand::new("own".to_owned(), Vec::new(), Provenance::Document)
            .with_frame_effect(DeclaredFrameEffect::Stated(None)),
    );
    let effects = collect_declared_frame_effects(registry, Some(&declared));
    assert_eq!(effects.len(), 1);
    assert_eq!(effects.get("::own"), Some(&None));
    assert_eq!(declared_frame_effect_for_metadata(&effects, "expr"), None);
    assert_eq!(
        declared_frame_effect_for_metadata(&effects, "candidate"),
        None
    );
    assert!(collect_declared_frame_effects(registry, None).is_empty());
}
