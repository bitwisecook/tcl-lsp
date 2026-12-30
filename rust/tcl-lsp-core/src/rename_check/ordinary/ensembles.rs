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

//! Which calls go through an ensemble of the renamed procedure's namespace.

use super::holder;
use super::lives::{is_in_a_body, runs_in_order};
use crate::member_sites::contains;
use crate::rename_check::Finding;
use crate::rename_check::leftovers::{Place, Scan};
use crate::rename_check::new_name::in_files;
use crate::rename_check::program::{File, Kind, Program, Statement};
use tcl_compiler::analyser::ensemble_dispatch::ObjectCommands;
use tcl_compiler::analyser::types::{EnsembleSubcommandTarget, EnsembleTable};
use tcl_compiler::signature_scan::types::EnsembleSubcommandProvenance;
use tcl_registry::Traits;
use tcl_syntax::naming::qualify;

/// How many words an ensemble takes in front of its subcommand.
#[derive(Clone, Copy)]
enum Parameters {
    Known(u32),
    Unknown,
}

impl Parameters {
    fn can_be(self, count: usize) -> bool {
        match self {
            Self::Known(known) => known as usize == count,
            Self::Unknown => true,
        }
    }
}

fn sources(file: &File<'_>, statement: &Statement) -> bool {
    let spec = file.document.registry.get(statement.command.name());
    spec.is_some_and(|spec| spec.traits.contains(Traits::SOURCES_FILE))
}

/// Whether a file of the program names another file that it loads.
fn loads_files(program: &Program<'_>) -> bool {
    program.files.iter().any(|file| {
        !file.document.analysis.package_requires.is_empty()
            || file.statements.iter().any(|one| sources(file, one))
    })
}

fn makes_ensemble(program: &Program<'_>, name: &str) -> bool {
    program.files.iter().any(|file| {
        let mut records = file.document.analysis.ensembles.iter();
        records.any(|record| record.ensemble == name)
    })
}

/// A call of the renamed method on an object that has the name of an ensemble:
/// only one of the two exists at a time.
pub(in crate::rename_check) fn edits_a_call_of_an_ensemble(
    program: &Program<'_>,
) -> Option<Finding> {
    let Kind::Method(_) = program.target.kind else {
        return None;
    };
    in_files(program, |file| {
        file.edits.iter().copied().find(|edit| {
            file.statement_at(edit.start())
                .filter(|(statement, index)| *index == 1 && statement.definition.is_none())
                .and_then(|(statement, _)| {
                    file.command_named(statement.command.name(), edit.start(), |name| {
                        makes_ensemble(program, name)
                            || program.files.iter().any(|file| {
                                ObjectCommands::of(file.document.analysis).may_include(name)
                            })
                    })
                })
                .is_some_and(|name| makes_ensemble(program, &name))
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: "the object has the name of an ensemble".to_owned(),
    })
}

/// An ensemble that finds the renamed procedure by `-subcommands {name}` and
/// also has a `-map`, whose key keeps the old name.
pub(in crate::rename_check) fn is_listed_beside_a_map(program: &Program<'_>) -> Option<Finding> {
    use EnsembleSubcommandProvenance::{Map, Subcommands};
    let Kind::Procedure(command) = &program.target.kind else {
        return None;
    };
    let entries = |table: &EnsembleTable, is_wanted: &dyn Fn(&EnsembleSubcommandTarget) -> bool| {
        matches!(table, EnsembleTable::Explicit(entries)
            if entries.iter().any(|(_, entry)| is_wanted(entry)))
    };
    let mapped: Vec<&str> = program
        .files
        .iter()
        .flat_map(|file| &file.document.analysis.ensembles)
        .filter(|record| entries(&record.table, &|entry| entry.provenance == Map))
        .map(|record| record.ensemble.as_str())
        .collect();
    in_files(program, |file| {
        let mut records = file.document.analysis.ensembles.iter();
        records
            .find(|record| {
                mapped.contains(&record.ensemble.as_str())
                    && entries(&record.table, &|entry| {
                        entry.provenance == Subcommands && qualify("::", &entry.target) == *command
                    })
            })
            .and_then(|record| file.statement_at(record.at))
            .map(|(statement, _)| statement.command.span)
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: "this ensemble can find the command by a name and by a map".to_owned(),
    })
}

/// The tables that `ensemble` can have at `offset` of the file `home`.
fn tables_at<'p>(
    program: &'p Program<'_>,
    ensemble: &str,
    home: &File<'_>,
    offset: u32,
) -> Vec<&'p EnsembleTable> {
    let of_file = |file: &'p File<'_>| {
        let records = file.document.analysis.ensembles.iter();
        records
            .filter(|record| record.ensemble == ensemble)
            .map(move |record| (file, record))
    };
    let mut records: Vec<_> = program.files.iter().flat_map(of_file).collect();
    let all = |records: &[(&File<'_>, &'p tcl_compiler::analyser::types::EnsembleRecord)]| {
        records.iter().map(|(_, record)| &record.table).collect()
    };
    let one_file = records.iter().all(|(file, _)| file.uri == records[0].0.uri);
    let is_sure = |file: &File<'_>, at| !is_in_a_body(file, at) && runs_in_order(file, at);
    if !one_file || records.iter().any(|(file, one)| !is_sure(file, one.at)) {
        return all(&records);
    }
    records.sort_by_key(|(_, record)| record.at);
    if records
        .first()
        .is_some_and(|(file, _)| file.uri == home.uri)
        && !is_in_a_body(home, offset)
    {
        records.retain(|(_, record)| record.at < offset);
    }
    records
        .last()
        .map(|(_, one)| &one.table)
        .into_iter()
        .collect()
}

/// Whether the code outside of bodies in `home` runs before any file makes the
/// ensemble: the file that makes it loads `home` first.
fn runs_before_it_exists(program: &Program<'_>, ensemble: &str, home: &File<'_>) -> bool {
    if !home.document.analysis.package_provides.is_empty() {
        return false;
    }
    let made_at = |file: &File<'_>| {
        let records = file.document.analysis.ensembles.iter();
        records
            .filter(|record| record.ensemble == ensemble)
            .map(|record| record.at)
            .min()
    };
    let mut is_loaded = false;
    let all_before = program.files.iter().all(|file| {
        let made = made_at(file);
        if file.uri == home.uri && made.is_some() {
            return false;
        }
        file.statements
            .iter()
            .filter(|one| sources(file, one))
            .all(|one| {
                is_loaded = true;
                let at = one.command.span.start();
                !is_in_a_body(file, at) && made.is_some_and(|made| at < made)
            })
    });
    is_loaded && all_before
}

impl Scan<'_, '_> {
    /// Whether `name` is the command of an object where the ensemble of that
    /// name can't be loaded, or was not made here.
    fn is_an_object(&self, name: &str, word: &str, offset: u32) -> bool {
        let files = &self.program.files;
        let objects =
            |file: &File<'_>| ObjectCommands::of(file.document.analysis).may_include(name);
        let is_ensemble = |file: &File<'_>| {
            let mut records = file.document.analysis.ensembles.iter();
            records.any(|record| record.ensemble == name)
        };
        if !makes_ensemble(self.program, name) {
            return files.iter().any(objects);
        }
        if is_ensemble(self.file) || loads_files(self.program) {
            return false;
        }
        // `sqlite3 db x`
        let is_a_handle = || {
            let registry = self.file.document.registry;
            self.file.statements.iter().any(|statement| {
                let command = &statement.command;
                command.span.start() < offset
                    && command.texts.get(1).is_some_and(|made| made == word)
                    && registry
                        .get(command.name())
                        .is_none_or(|spec| spec.required_package.is_some())
            })
        };
        files.iter().any(objects) || is_a_handle()
    }

    /// Whether the place is a key that stays in the map of an ensemble:
    /// `-map [dict create name ::n::name]`.
    pub(super) fn is_a_map_key(&self, place: &Place<'_>) -> bool {
        let statement = &place.statement.command;
        let Some(target) = statement.texts.get(place.index + 1) else {
            return false;
        };
        let mut records = self.file.document.analysis.ensembles.iter();
        place.whole
            && records.any(|record| {
                let EnsembleTable::Explicit(entries) = &record.table else {
                    return false;
                };
                let makes_it = |outer: &Statement| {
                    contains(outer.command.span, place.span.start())
                        && outer.command.span != statement.span
                };
                self.file
                    .statement_at(record.at)
                    .is_some_and(|(outer, _)| makes_it(outer))
                    && entries.iter().any(|(key, entry)| {
                        *key == self.program.target.name
                            && entry.provenance == EnsembleSubcommandProvenance::Map
                            && target.trim_start_matches(':')
                                == entry.target.trim_start_matches(':')
                    })
            })
    }

    /// Where the call of the ensemble of the command's namespace starts, if
    /// the place is its subcommand.
    pub(super) fn ensemble_before(&self, command: &str, place: &Place<'_>) -> Option<u32> {
        let before = self.before(place);
        let head_end = before.trim_end_matches([' ', '\t']);
        if head_end.len() == before.len() {
            return None;
        }
        let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
        let start = head_end.trim_end_matches(is_part).len();
        let is_next = self
            .finds_by_ensemble(command, place, &head_end[start..])
            .is_some_and(|parameters| parameters.can_be(0));
        if is_next {
            return u32::try_from(start).ok();
        }
        // Behind the parameters: `ensemble 1 name`.
        let statement = &place.statement.command;
        self.finds_by_ensemble(command, place, statement.name())
            .is_some_and(|parameters| {
                place.index > 1 && place.whole && parameters.can_be(place.index - 1)
            })
            .then_some(statement.span.start())
    }

    /// The parameters in front of the subcommand, if `word` is an ensemble that
    /// can find the command.
    fn finds_by_ensemble(
        &self,
        command: &str,
        place: &Place<'_>,
        word: &str,
    ) -> Option<Parameters> {
        let offset = place.span.start();
        let ensemble = self.file.command_named(word, offset, |name| {
            makes_ensemble(self.program, name) || self.is_an_object(name, word, offset)
        })?;
        let finds_it = tables_at(self.program, &ensemble, self.file, offset)
            .into_iter()
            .any(|table| match table {
                EnsembleTable::Exports(namespace) => qualify("::", namespace) == holder(command),
                // `-subcommands {name}` finds the command by the name.
                EnsembleTable::Explicit(entries) => {
                    entries.is_empty()
                        || entries.iter().any(|(_, entry)| {
                            entry.provenance == EnsembleSubcommandProvenance::Subcommands
                                && qualify("::", &entry.target) == command
                        })
                }
            });
        if !finds_it
            || self.is_an_object(&ensemble, word, offset)
            || !is_in_a_body(self.file, offset)
                && runs_before_it_exists(self.program, &ensemble, self.file)
        {
            return None;
        }
        let mut known = self.program.files.iter().filter_map(|file| {
            let known = &file.document.analysis.ensemble_parameters;
            known.get(&ensemble).copied()
        });
        let first = known.next().unwrap_or(Some(0));
        let count = first.filter(|_| known.all(|other| other == first));
        Some(count.map_or(Parameters::Unknown, Parameters::Known))
    }
}
