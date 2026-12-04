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

//! Cell-content SSA over program-point bound accesses. Versions follow CFG
//! predecessors and overlapping writes, never block enumeration order.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use tcl_registry::facts::FactView;

use crate::state_ssa::{
    CfgStatePosition, StateClobber, StateDef, StateOp, StatePhi, StateSite, StateSsa,
    StateSsaError, StateUse, StateVersion,
};
use tcl_binding::command_binding::cfg::{BlockId, Function};
use tcl_binding::place_bridge::{read_places_at, terminator_read_places_at};
use tcl_binding::variable_bindings::PointResolveContexts;
use tcl_names::place::{Place, overlap};

#[derive(Debug, Clone)]
struct Access {
    site: StateSite,
    location: Place,
    writes: bool,
    clobber: bool,
    version: StateVersion,
}

/// Build real reaching cell-state versions for every bound access. A returned
/// error preserves the absence of facts rather than manufacturing a graph.
///
/// # Errors
/// Returns a version-exhaustion error when the graph cannot represent another state version.
pub fn build_cell_state_ssa(
    cfg: &Function,
    points: &PointResolveContexts,
    registry: FactView<'_>,
) -> Result<StateSsa<Place>, StateSsaError> {
    let accesses = collect_accesses(cfg, points, registry)?;
    let mut locations = Vec::new();
    for access in accesses.values().flatten() {
        if !locations.contains(&access.location) {
            locations.push(access.location.clone());
        }
    }
    let predecessors = predecessors(cfg);
    let mut next_version = accesses
        .values()
        .flatten()
        .map(|access| access.version.raw())
        .max()
        .unwrap_or(0);
    let mut abrupt = BTreeMap::new();
    for &edge in &cfg.exception_edges {
        abrupt.insert(edge, allocate(&mut next_version)?);
    }
    let phis = allocate_phis(&predecessors, cfg.entry, locations.len(), &mut next_version)?;
    let exits = solve_versions(cfg, &accesses, &locations, &predecessors, &phis, &abrupt);
    materialise(
        cfg,
        &accesses,
        &locations,
        &predecessors,
        &phis,
        &exits,
        &abrupt,
    )
}

fn address(mut place: Place) -> Place {
    place.observed = false;
    place.name_reads.clear();
    if let Some(index) = &mut place.index {
        index.read_places.clear();
    }
    for key in &mut place.keys {
        key.read_places.clear();
    }
    place
}

fn allocate(next: &mut u32) -> Result<StateVersion, StateSsaError> {
    *next = next.checked_add(1).ok_or(StateSsaError::VersionExhausted)?;
    Ok(StateVersion::new(*next))
}

fn collect_accesses(
    cfg: &Function,
    points: &PointResolveContexts,
    registry: FactView<'_>,
) -> Result<BTreeMap<BlockId, Vec<Access>>, StateSsaError> {
    let mut accesses = BTreeMap::new();
    let mut next = 0;
    let represented_writes: std::collections::HashSet<_> = cfg
        .blocks
        .values()
        .flat_map(|block| {
            block
                .statements
                .iter()
                .map(|statement| statement.span().start())
        })
        .collect();
    let ids: BTreeSet<_> = cfg.blocks.keys().copied().collect();
    for id in ids {
        let block = &cfg.blocks[&id];
        let mut block_accesses = Vec::new();
        for (index, statement) in block.statements.iter().enumerate() {
            block_accesses.extend(collect_statement_accesses(
                statement,
                (id, index),
                points,
                registry,
                &represented_writes,
                &mut next,
            )?);
        }
        if let Some(terminator) = &block.terminator {
            block_accesses.extend(collect_terminator_accesses(
                terminator,
                id,
                points,
                registry,
                &represented_writes,
                &mut next,
            )?);
        }
        accesses.insert(id, block_accesses);
    }
    Ok(accesses)
}

fn collect_terminator_accesses(
    terminator: &tcl_binding::command_binding::cfg::Terminator,
    block: BlockId,
    points: &PointResolveContexts,
    registry: FactView<'_>,
    represented_writes: &std::collections::HashSet<u32>,
    next: &mut u32,
) -> Result<Vec<Access>, StateSsaError> {
    let reads = terminator_read_places_at(terminator, block, points, registry);
    let mut clobbers =
        unrepresented_read_clobbers(points, (block, usize::MAX), registry, represented_writes);
    if reads.iter().chain(&clobbers).any(|place| place.observed) {
        clobbers.push(tcl_names::place::unknown_top());
    }
    clobbers
        .into_iter()
        .map(|place| (place, true))
        .chain(reads.into_iter().map(|place| (place, false)))
        .enumerate()
        .map(|(ordinal, (location, clobber))| {
            Ok(Access {
                site: StateSite::terminator(
                    block,
                    u32::try_from(ordinal).map_err(|_| StateSsaError::VersionExhausted)?,
                ),
                location: address(location),
                writes: clobber,
                clobber,
                version: if clobber {
                    allocate(next)?
                } else {
                    StateVersion::INITIAL
                },
            })
        })
        .collect()
}

fn collect_statement_accesses(
    statement: &tcl_binding::command_binding::ir::Statement,
    point: (BlockId, usize),
    points: &PointResolveContexts,
    registry: FactView<'_>,
    represented_writes: &std::collections::HashSet<u32>,
    next: &mut u32,
) -> Result<Vec<Access>, StateSsaError> {
    let (block, index) = point;
    let index_u32 = u32::try_from(index).map_err(|_| StateSsaError::VersionExhausted)?;
    let before = points.before_statement(block, index);
    let after = points.after_statement(block, index);
    let definitions: Vec<_> =
        tcl_binding::place_bridge::def_places_at(statement, block, index, points, registry)
            .into_iter()
            .collect();
    let destructive = tcl_binding::place_bridge::statement_destruction_places_at(
        statement, block, index, points, registry,
    )
    .into_iter()
    .filter(|location| !definitions.contains(location));
    let scoped_clobbers =
        tcl_binding::dictionary_bindings::scope_marker_effects(statement, before, registry)
            .map_or_else(Vec::new, |effects| effects.clobbers);
    let nested = unrepresented_read_clobbers(points, point, registry, represented_writes);
    let reads = read_places_at(statement, block, index, points, registry);
    let before_read = reads
        .iter()
        .chain(&nested)
        .any(|place| place.observed)
        .then(tcl_names::place::unknown_top);
    let mut selected: Vec<_> = nested
        .into_iter()
        .chain(scoped_clobbers)
        .chain(before_read)
        .map(|location| (location, true, true))
        .chain(reads.into_iter().map(|location| (location, false, false)))
        .chain(definitions.iter().cloned().map(|location| {
            let clobber = location.dynamic;
            (location, true, clobber)
        }))
        .chain(destructive.map(|location| (location, true, true)))
        .collect();
    if statement.has_opaque_native_accesses()
        || selected
            .iter()
            .any(|(location, writes, _)| *writes && location.observed)
        || (tcl_binding::place_bridge::is_clobber_with_metadata_context(
            statement,
            registry,
            points
                .source_metadata_owner()
                .metadata_context(registry)
                .and_then(tcl_binding::registry_invocation::InvocationMetadataSelection::context),
        ) && after.dynamic_bindings)
    {
        selected.push((tcl_names::place::unknown_top(), true, true));
    }
    selected
        .into_iter()
        .enumerate()
        .map(|(ordinal, (location, writes, clobber))| {
            Ok(Access {
                site: StateSite::statement(
                    block,
                    index_u32,
                    u32::try_from(ordinal).map_err(|_| StateSsaError::VersionExhausted)?,
                ),
                location: address(location),
                writes,
                clobber,
                version: if writes {
                    allocate(next)?
                } else {
                    StateVersion::INITIAL
                },
            })
        })
        .collect()
}

// Read inventories are lexical, so an unrepresented nested store forgets the
// affected contents before this read group without inventing execution order.
fn unrepresented_read_clobbers(
    points: &PointResolveContexts,
    point: (BlockId, usize),
    registry: FactView<'_>,
    represented_writes: &std::collections::HashSet<u32>,
) -> Vec<Place> {
    let mut nested_clobbers = Vec::new();
    let lexical = points
        .source_reads_at(point.0, point.1)
        .iter()
        .map(|access| {
            (
                access.place_in_context(&access.variable_context, registry),
                access.variable_context.as_ref(),
            )
        });
    let executed = points
        .source_tokens_at(point.0, point.1)
        .into_iter()
        .flat_map(|tokens| {
            tcl_binding::place_bridge::invocation_execution_read_contexts(tokens, registry)
        });
    collect_unrepresented_reads(
        lexical.chain(executed),
        represented_writes,
        &mut nested_clobbers,
    );
    if let Some(tokens) = points.source_tokens_at(point.0, point.1) {
        match tcl_binding::place_bridge::argument_calls(
            tokens,
            registry,
            tcl_binding::place_bridge::ArgumentReadInput::for_owner(
                points.source_metadata_owner(),
                registry,
            ),
        ) {
            Some(calls) => {
                for nested in calls {
                    if let Some(tokens) = nested.tokens {
                        collect_unrepresented_reads(
                            tcl_binding::place_bridge::invocation_execution_read_contexts(
                                &tokens, registry,
                            )
                            .into_iter(),
                            represented_writes,
                            &mut nested_clobbers,
                        );
                    }
                }
            }
            None => nested_clobbers.push(tcl_names::place::unknown_top()),
        }
    }

    if points.source_arguments_unknown_at(point.0, point.1, registry)
        && !nested_clobbers
            .iter()
            .any(|place| place.kind == tcl_names::place::PlaceKind::Unknown)
    {
        nested_clobbers.push(tcl_names::place::unknown_top());
    }
    nested_clobbers
}

fn collect_unrepresented_reads<'a>(
    reads: impl Iterator<Item = (Place, &'a tcl_binding::var_resolve::ResolveContext)>,
    represented_writes: &std::collections::HashSet<u32>,
    nested_clobbers: &mut Vec<Place>,
) {
    for (location, context) in reads {
        let origin = context.contents_origin(&location);
        let represented = match origin {
            tcl_binding::var_resolve::ContentsOrigin::Incoming => true,
            tcl_binding::var_resolve::ContentsOrigin::WrittenAt(source) => {
                represented_writes.contains(&source)
            }
            tcl_binding::var_resolve::ContentsOrigin::Alternatives { writes, .. } => writes
                .iter()
                .all(|source| represented_writes.contains(source)),
            tcl_binding::var_resolve::ContentsOrigin::Unknown => false,
        };
        if (!represented || location.observed) && !nested_clobbers.contains(&location) {
            nested_clobbers.push(location);
        }
    }
}

fn predecessors(cfg: &Function) -> BTreeMap<BlockId, Vec<BlockId>> {
    let mut result: BTreeMap<BlockId, Vec<BlockId>> =
        cfg.blocks.keys().map(|&id| (id, Vec::new())).collect();
    for &id in cfg.blocks.keys() {
        for successor in cfg.block_successors(id) {
            result.entry(successor).or_default().push(id);
        }
    }
    for incoming in result.values_mut() {
        incoming.sort_unstable();
        incoming.dedup();
    }
    result
}

fn allocate_phis(
    predecessors: &BTreeMap<BlockId, Vec<BlockId>>,
    entry: BlockId,
    location_count: usize,
    next: &mut u32,
) -> Result<BTreeMap<(BlockId, usize), StateVersion>, StateSsaError> {
    let mut phis = BTreeMap::new();
    for (&id, incoming) in predecessors {
        if incoming.len() > 1 || (id == entry && !incoming.is_empty()) {
            for location in 0..location_count {
                phis.insert((id, location), allocate(next)?);
            }
        }
    }
    Ok(phis)
}

fn entry_versions(
    id: BlockId,
    count: usize,
    predecessors: &BTreeMap<BlockId, Vec<BlockId>>,
    phis: &BTreeMap<(BlockId, usize), StateVersion>,
    exits: &HashMap<BlockId, Vec<StateVersion>>,
    abrupt: &BTreeMap<(BlockId, BlockId), StateVersion>,
) -> Vec<StateVersion> {
    (0..count)
        .map(|location| {
            phis.get(&(id, location)).copied().unwrap_or_else(|| {
                predecessors
                    .get(&id)
                    .and_then(|incoming| incoming.first())
                    .map_or(StateVersion::INITIAL, |parent| {
                        edge_version(*parent, id, location, exits, abrupt)
                    })
            })
        })
        .collect()
}

fn edge_version(
    source: BlockId,
    target: BlockId,
    location: usize,
    exits: &HashMap<BlockId, Vec<StateVersion>>,
    abrupt: &BTreeMap<(BlockId, BlockId), StateVersion>,
) -> StateVersion {
    abrupt.get(&(source, target)).copied().unwrap_or_else(|| {
        exits
            .get(&source)
            .map_or(StateVersion::INITIAL, |versions| versions[location])
    })
}

fn apply_write(versions: &mut [StateVersion], locations: &[Place], access: &Access) {
    if access.writes {
        for (index, location) in locations.iter().enumerate() {
            if overlap(&access.location, location) {
                versions[index] = access.version;
            }
        }
    }
}

fn solve_versions(
    cfg: &Function,
    accesses: &BTreeMap<BlockId, Vec<Access>>,
    locations: &[Place],
    predecessors: &BTreeMap<BlockId, Vec<BlockId>>,
    phis: &BTreeMap<(BlockId, usize), StateVersion>,
    abrupt: &BTreeMap<(BlockId, BlockId), StateVersion>,
) -> HashMap<BlockId, Vec<StateVersion>> {
    let mut exits = HashMap::new();
    let mut changed = true;
    while changed {
        changed = false;
        for (&id, block_accesses) in accesses {
            let mut state = entry_versions(id, locations.len(), predecessors, phis, &exits, abrupt);
            if id == cfg.entry && predecessors[&id].is_empty() {
                state.fill(StateVersion::INITIAL);
            }
            for access in block_accesses {
                apply_write(&mut state, locations, access);
            }
            if exits.get(&id) != Some(&state) {
                exits.insert(id, state);
                changed = true;
            }
        }
    }
    exits
}

fn materialise(
    cfg: &Function,
    accesses: &BTreeMap<BlockId, Vec<Access>>,
    locations: &[Place],
    predecessors: &BTreeMap<BlockId, Vec<BlockId>>,
    phis: &BTreeMap<(BlockId, usize), StateVersion>,
    exits: &HashMap<BlockId, Vec<StateVersion>>,
    abrupt: &BTreeMap<(BlockId, BlockId), StateVersion>,
) -> Result<StateSsa<Place>, StateSsaError> {
    let mut operations = Vec::new();
    for (&(source, target), &version) in abrupt {
        operations.push(StateOp::Clobber(StateClobber {
            location: tcl_names::place::unknown_top(),
            version,
            site: StateSite::edge(source, target, CfgStatePosition::Terminator { ordinal: 0 }),
        }));
    }
    for (&(id, location), &version) in phis {
        operations.push(StateOp::Phi(StatePhi {
            location: locations[location].clone(),
            version,
            incoming: predecessors[&id]
                .iter()
                .map(|&parent| (parent, edge_version(parent, id, location, exits, abrupt)))
                .collect(),
            includes_initial: id == cfg.entry,
            site: StateSite::phi(
                id,
                u32::try_from(location).map_err(|_| StateSsaError::VersionExhausted)?,
            ),
        }));
    }
    for (&id, block_accesses) in accesses {
        let mut state = entry_versions(id, locations.len(), predecessors, phis, exits, abrupt);
        for access in block_accesses {
            let location = access.location.clone();
            let site = access.site.clone();
            operations.push(if access.writes {
                if access.clobber {
                    StateOp::Clobber(StateClobber {
                        location,
                        site,
                        version: access.version,
                    })
                } else {
                    StateOp::Def(StateDef {
                        location,
                        site,
                        version: access.version,
                    })
                }
            } else {
                let index = locations
                    .iter()
                    .position(|location| location == &access.location)
                    .expect("access location collected");
                StateOp::Use(StateUse {
                    location,
                    site,
                    reaching_version: state[index],
                })
            });
            apply_write(&mut state, locations, access);
        }
    }
    StateSsa::new(operations)
}
