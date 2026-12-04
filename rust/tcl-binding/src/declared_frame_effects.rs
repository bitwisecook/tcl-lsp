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

//! Document-declared frame metadata, separate from original source or runtime lookup.

use crate::command_binding::ir::DeclaredFrameEffects;
use tcl_registry::FrameEffectSpec;
use tcl_registry::facts::FactView;
use tcl_registry::model::{DeclaredSurface, DocumentCommandSurface};

/// Retain stated effects from unambiguous selected declaration descriptor keys.
/// The registry's selected command takes precedence; conflicting descriptor
/// coordinates withdraw metadata instead of choosing a binding by display text.
#[must_use]
pub fn collect_declared_frame_effects(
    registry: FactView<'_>,
    declared: Option<&DeclaredSurface>,
) -> DeclaredFrameEffects {
    let surface = DocumentCommandSurface::new(registry, declared);
    let effects: std::collections::BTreeMap<_, _> = surface
        .plain_call_frame_effect_descriptor_keys()
        .map(|(key, effect)| (key.label(), effect))
        .collect();
    tcl_registry::unique_command_descriptor_coordinates(surface.declared_descriptor_keys())
        .filter(|(_, key)| registry.get(key.label()).is_none())
        .filter_map(|(coordinate, key)| Some((coordinate, *effects.get(key.label())?)))
        .collect()
}

/// Read catalogue-only frame metadata with the registry's descriptor coordinate.
/// The caller must independently select a standalone metadata path; this cannot
/// replace original source-schema selection or establish an entered Native frame.
#[must_use]
pub fn declared_frame_effect_for_metadata(
    effects: &DeclaredFrameEffects,
    label: &str,
) -> Option<FrameEffectSpec> {
    effects
        .get(&tcl_registry::rooted_command_descriptor_label(label))
        .copied()
        .flatten()
}
