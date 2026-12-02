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

//! Closed source evidence for the in-tree tcllib surface.

mod table;

pub(crate) fn apply(group: &str, specs: &mut [crate::CommandSpec]) {
    debug_assert_eq!(group, "tcllib");
    crate::closed_evidence::apply(table::CLOSED, specs);
}
#[cfg(test)]
mod tests {
    use super::table::CLOSED;
    use crate::result_stability::ResultStability;
    use crate::side_effects::SideEffect;
    use crate::world_effect::WorldEffectDescriptor;
    use crate::{CompletionDescriptor, knowledge::Knowledge};

    fn closed_surfaces(
        command: &str,
        subcommand: &str,
    ) -> Option<&'static [tcl_dialect::model::SpecSurface]> {
        CLOSED.iter().find_map(|&(head, member, surfaces)| {
            (head == command && member == subcommand).then_some(surfaces)
        })
    }

    /// The authored facts of a row that its closed domains would override:
    /// an effect, a world access, a non-normal completion, or a result
    /// dependency the row states.
    fn overridden_facts(
        side_effects: Knowledge<&'static [SideEffect]>,
        world_effects: Knowledge<WorldEffectDescriptor>,
        completion: Knowledge<CompletionDescriptor>,
        result_stability: Knowledge<ResultStability>,
    ) -> Vec<String> {
        let mut overridden = Vec::new();
        if !side_effects.lower_bound().is_empty() {
            overridden.push(format!("side_effects {:?}", side_effects.lower_bound()));
        }
        if let Some(world) = world_effects.stated()
            && !world.is_effect_free()
        {
            overridden.push(format!("world_effects {:?}", world.static_footprint));
        }
        if let Some(descriptor) = completion.stated()
            && !crate::purity::completes_normally_or_raises(descriptor)
        {
            overridden.push(format!("completion {:?}", descriptor.codes));
        }
        if let Some(stability) = result_stability.stated()
            && stability != ResultStability::ReferentiallyTransparent
        {
            overridden.push(format!("result_stability {stability:?}"));
        }
        overridden
    }

    /// The evidence only closes what a row's own authored facts leave open:
    /// a closed row never overrides an effect, a non-normal completion or a
    /// result dependency the row states.
    #[test]
    fn no_closed_row_overrides_an_authored_fact() {
        let mut contradictions = Vec::new();
        let mut found = std::collections::HashSet::new();
        for spec in crate::commands::tcllib::authored_tcllib_command_specs() {
            if closed_surfaces(spec.name, "").is_some() {
                found.insert((spec.name, ""));
                let overridden = overridden_facts(
                    spec.side_effects,
                    spec.world_effects,
                    spec.completion,
                    spec.result_stability,
                );
                if !overridden.is_empty() {
                    contradictions.push(format!("{}: {overridden:?}", spec.name));
                }
            }
            for sub in spec.subcommands {
                if closed_surfaces(spec.name, sub.name).is_none() {
                    continue;
                }
                found.insert((spec.name, sub.name));
                // A subcommand's evidence replaces the effects it would
                // inherit, which are its ensemble's union over every
                // subcommand; only its own stated facts may contradict it.
                let overridden = overridden_facts(
                    sub.side_effects,
                    sub.world_effects,
                    sub.completion,
                    sub.result_stability,
                );
                if !overridden.is_empty() {
                    contradictions.push(format!("{} {}: {overridden:?}", spec.name, sub.name));
                }
            }
        }
        let unmatched: Vec<_> = CLOSED
            .iter()
            .filter(|&&(c, s, _)| !found.contains(&(c, s)))
            .collect();
        assert!(
            unmatched.is_empty(),
            "evidenced rows with no shipped row: {unmatched:?}"
        );
        assert!(contradictions.is_empty(), "{contradictions:#?}");
    }
}
