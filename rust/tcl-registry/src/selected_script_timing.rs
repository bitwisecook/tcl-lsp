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

//! Script-position timing from the retained selected invocation, without text
//! stand-ins for unknown operand objects or execution/admission permission.

use crate::hover::ScriptTiming;
use crate::spec::{CommandSpec, SubCommand};
use crate::{ArgRole, CommandPrefixArguments, InvocationArguments, ResolvedInvocation};

#[derive(Debug, Clone, Copy)]
pub(crate) struct SelectedScriptMetadata<'r> {
    pub(crate) command: &'r CommandSpec,
    pub(crate) subcommand: Option<&'r SubCommand>,
}

impl SelectedScriptMetadata<'_> {
    /// Timing is independent of whether an ordinal is an owned script role.
    /// Case descriptors supply their own script-container positions.
    pub(crate) fn timing_at(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        index: usize,
    ) -> Option<ScriptTiming> {
        let default = if invocation
            .semantics
            .traits
            .contains(crate::Traits::DEFERS_BODY)
        {
            ScriptTiming::Deferred
        } else {
            ScriptTiming::SameInvocation
        };
        self.timing_at_with_default(invocation, index, default)
    }

    pub(crate) fn timing_at_with_default(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        index: usize,
        default: ScriptTiming,
    ) -> Option<ScriptTiming> {
        let arguments = invocation.words.arguments();
        let count = arguments.exact_argv_len()?;
        let offset = invocation.semantics.argument_offset;
        if index < offset
            || index >= count
            || !invocation
                .semantics
                .arity
                .accepts(invocation.argument_count_for_arity()?)
        {
            return None;
        }
        let (_, _, resolver) = self.descriptors();
        let timings = resolver.map(|resolver| resolver(arguments.slice_from(offset)));
        let timing = timings
            .as_ref()
            .and_then(|timings| {
                timings
                    .iter()
                    .find(|(at, _)| offset + usize::from(*at) == index)
            })
            .map_or(default, |(_, timing)| *timing);
        let mut positions = vec![(index, timing)];
        extend_option_timings(
            &mut positions,
            invocation,
            arguments.slice_from(offset),
            offset,
            timings.as_deref(),
        )?;
        positions
            .iter()
            .find(|(at, _)| *at == index)
            .map(|(_, timing)| *timing)
    }

    pub(crate) fn deferred_arguments(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        roles: &[(u8, ArgRole)],
        roles_complete: bool,
    ) -> Option<Vec<usize>> {
        Some(
            self.script_arguments(invocation, roles, roles_complete)?
                .into_iter()
                .filter_map(|(index, timing)| (timing == ScriptTiming::Deferred).then_some(index))
                .collect(),
        )
    }

    pub(crate) fn lookup_arguments(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        roles: &[(u8, ArgRole)],
        roles_complete: bool,
    ) -> Option<Vec<(usize, crate::ScriptLookupScope)>> {
        let scope = self
            .subcommand
            .and_then(|sub| sub.script_lookup_scope)
            .or(self.command.script_lookup_scope)?;
        Some(
            self.script_arguments(invocation, roles, roles_complete)?
                .into_iter()
                .filter_map(|(index, timing)| {
                    (timing != ScriptTiming::ReferenceOnly).then_some((index, scope))
                })
                .collect(),
        )
    }

    pub(crate) fn prefix_arguments(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        roles: &[(u8, ArgRole)],
        roles_complete: bool,
    ) -> Option<Vec<(usize, crate::AppendedArity)>> {
        let executable = self.script_arguments(invocation, roles, roles_complete)?;
        let arguments = invocation.words.arguments();
        let offset = invocation.semantics.argument_offset;
        let selected = arguments.slice_from(offset);
        let (prefixes, resolver, _) = self.descriptors();
        let mut positions = if let Some(resolver) = resolver {
            resolver(CommandPrefixArguments::from_invocation_arguments(selected))
                .into_iter()
                .filter_map(|(index, arity)| {
                    offset
                        .checked_add(usize::from(index))
                        .map(|index| (index, arity))
                })
                .collect::<Vec<_>>()
        } else {
            prefixes
                .iter()
                .filter_map(|&(index, arity)| {
                    offset
                        .checked_add(usize::from(index))
                        .map(|index| (index, arity))
                })
                .collect()
        };
        let options = invocation.semantics.options;
        let available: Vec<_> = options.available().collect();
        let takes_prefix = available
            .iter()
            .any(|option| option.value_role() == Some(ArgRole::CommandPrefix));
        let end = if takes_prefix {
            options.leading_word_count(selected)?
        } else {
            0
        };
        let mut index = options.positional_prefix_words;
        while index < end {
            let option = crate::spec::resolve_available_option_prefix_with(
                &available,
                selected.literal_at(index)?,
                options.prefix_matching,
            )?;
            let width = option.value_word_count_for_arguments(selected, index)?;
            if option.value_role() == Some(ArgRole::CommandPrefix) {
                positions.extend(
                    (index + 1..index + 1 + width)
                        .map(|at| (offset + at, option.value_appended_arity())),
                );
            }
            index += 1 + width;
        }
        positions.retain(|(index, _)| {
            executable
                .iter()
                .any(|&(at, timing)| at == *index && timing != ScriptTiming::ReferenceOnly)
        });
        positions.sort_unstable_by_key(|&(index, _)| index);
        positions.dedup();
        Some(positions)
    }

    pub(crate) fn plain_script_arguments(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        roles: &[(u8, ArgRole)],
        roles_complete: bool,
    ) -> Option<Vec<usize>> {
        let executable = self.script_arguments(invocation, roles, roles_complete)?;
        let prefixes = self.prefix_arguments(invocation, roles, roles_complete)?;
        let offset = invocation.semantics.argument_offset;
        let option_roles = invocation
            .semantics
            .options
            .value_roles(invocation.words.arguments().slice_from(offset))?;
        Some(
            executable
                .into_iter()
                .filter_map(|(index, timing)| {
                    let plain_role = |role| matches!(role, ArgRole::Body | ArgRole::CommandPrefix);
                    let declared = roles.iter().any(|&(at, role)| {
                        offset.checked_add(usize::from(at)) == Some(index) && plain_role(role)
                    }) || option_roles.iter().any(|&(at, role)| {
                        offset.checked_add(at) == Some(index) && plain_role(role)
                    }) || prefixes.iter().any(|&(at, _)| at == index);
                    (declared && timing != ScriptTiming::ReferenceOnly).then_some(index)
                })
                .collect(),
        )
    }

    pub(crate) fn script_arguments(
        self,
        invocation: &ResolvedInvocation<'_, '_>,
        roles: &[(u8, ArgRole)],
        roles_complete: bool,
    ) -> Option<Vec<(usize, ScriptTiming)>> {
        if !roles_complete
            || !invocation
                .argument_count_for_arity()
                .is_some_and(|count| invocation.semantics.arity.accepts(count))
            || !matches!(
                invocation.subcommand,
                crate::resolved_invocation::SubcommandResolution::NotApplicable
                    | crate::resolved_invocation::SubcommandResolution::Exact(_)
                    | crate::resolved_invocation::SubcommandResolution::UniquePrefix(_)
            )
        {
            return None;
        }
        let arguments = invocation.words.arguments();
        let count = arguments.exact_argv_len()?;
        let offset = invocation.semantics.argument_offset;
        if roles.is_empty()
            && count > offset + 1
            && invocation
                .semantics
                .arg_role_resolver_roles
                .iter()
                .any(|role| role.has_script_timing())
        {
            // A concatenated or otherwise unclassified script retains its
            // deferred payload obligation even without one operand position.
            // A lone operand cannot be concatenated: its resolver has decided.
            return None;
        }
        let selected = arguments.slice_from(offset);
        let mut positions: Vec<usize> = roles
            .iter()
            .filter(|(_, role)| role.has_script_timing())
            .filter_map(|(index, _)| offset.checked_add(usize::from(*index)))
            .collect();
        let (prefixes, prefix_resolver, timing_resolver) = self.descriptors();
        if let Some(resolver) = prefix_resolver {
            positions.extend(
                resolver(CommandPrefixArguments::from_invocation_arguments(selected))
                    .into_iter()
                    .filter_map(|(index, _)| offset.checked_add(usize::from(index))),
            );
        } else {
            positions.extend(
                prefixes
                    .iter()
                    .filter_map(|(index, _)| offset.checked_add(usize::from(*index))),
            );
        }
        let default = if invocation
            .semantics
            .traits
            .contains(crate::traits::Traits::DEFERS_BODY)
        {
            ScriptTiming::Deferred
        } else {
            ScriptTiming::SameInvocation
        };
        let timings = timing_resolver.map(|resolver| resolver(selected));
        let mut positions: Vec<_> = positions
            .into_iter()
            .filter(|&index| index < count)
            .map(|index| {
                let timing = timings.as_ref().map_or(default, |timings| {
                    timings
                        .iter()
                        .find(|(at, _)| offset + usize::from(*at) == index)
                        .map_or(default, |(_, timing)| *timing)
                });
                (index, timing)
            })
            .collect();
        extend_option_timings(
            &mut positions,
            invocation,
            selected,
            offset,
            timings.as_deref(),
        )?;
        positions.sort_unstable_by_key(|&(index, _)| index);
        positions.dedup();
        Some(positions)
    }
    fn descriptors(
        self,
    ) -> (
        &'static [(u8, crate::arg_role::AppendedArity)],
        Option<crate::spec::CommandPrefixResolver>,
        Option<crate::spec::ScriptTimingResolver>,
    ) {
        self.subcommand.map_or(
            (
                self.command.command_prefixes,
                self.command.command_prefix_resolver,
                self.command.script_timing_resolver,
            ),
            |sub| {
                (
                    sub.command_prefixes,
                    sub.command_prefix_resolver,
                    sub.script_timing_resolver,
                )
            },
        )
    }
}

fn extend_option_timings(
    positions: &mut Vec<(usize, ScriptTiming)>,
    invocation: &ResolvedInvocation<'_, '_>,
    arguments: InvocationArguments<'_>,
    offset: usize,
    timings: Option<&[(u8, ScriptTiming)]>,
) -> Option<()> {
    let options = invocation.semantics.options;
    let available: Vec<_> = options.available().collect();
    // Which words are options does not matter when no option takes a script.
    if available
        .iter()
        .all(|option| option.value_script_timing().is_none())
    {
        return Some(());
    }
    let end = options.leading_word_count(arguments)?;
    let mut index = options.positional_prefix_words;
    while index < end {
        let word = arguments.literal_at(index)?;
        let option = crate::spec::resolve_available_option_prefix_with(
            &available,
            word,
            options.prefix_matching,
        )?;
        let width = option.value_word_count_for_arguments(arguments, index)?;
        if let Some(timing) = option.value_script_timing() {
            for at in index + 1..index + 1 + width {
                let absolute = offset + at;
                positions.retain(|&(position, _)| position != absolute);
                let selected = timings
                    .and_then(|timings| {
                        timings
                            .iter()
                            .find(|(position, _)| usize::from(*position) == at)
                    })
                    .map_or(timing, |(_, timing)| *timing);
                positions.push((absolute, selected));
            }
        }
        index += 1 + width;
    }
    Some(())
}
