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

//! W123 and classes created under a computed name (#3866): `oo::class create
//! $k` makes the command that `$k` holds. Where the values of the
//! word are written here, exactly those classes exist. Otherwise a class that
//! `oo::define` extends may be the one: the definer fails unless it exists.

use std::collections::{HashMap, HashSet};

use tcl_core_types::DiagCode;
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_syntax::word_rules::WordValueRules;

use super::{ProvenSite, ProvenWords, StatementId, WordAddress, WordIndex};
use crate::analyser::state::Analyser;
use crate::codegen::helpers::split_list_values;
use crate::compilation_unit::FunctionUnit;
use crate::ir::Statement;
use crate::naming::{is_dynamic_word, key_tail, qualify};
use crate::ssa::{SsaStatement, Symbol};
use crate::value_provenance::defining_statements;
use crate::value_shapes::parse_command_substitution_with_config;

/// A statement, with the unit that runs it.
type Place<'u> = (&'u FunctionUnit, &'u SsaStatement);

/// How many assignments and substitutions a name is followed through.
const MAX_COPIES: u8 = 8;

/// What is known of the name that a class creation computes.
enum Made {
    /// The qualified names it may take.
    Names(Vec<String>),
    /// Any name that starts and ends with these texts.
    Open { start: String, end: String },
}

/// A class creation with a computed name.
pub(super) struct ComputedClass {
    made: Made,
    /// Where the creation is written.
    at: u32,
    /// Where its name word is written.
    name_at: u32,
}

impl Analyser {
    /// The classes that `sites` create under a name the walk couldn't read.
    pub(super) fn computed_classes(
        &self,
        sites: &[ProvenSite],
        proven: &[Option<ProvenWords<'_>>],
        index: &WordIndex<'_>,
        config: LexerConfig,
    ) -> Vec<ComputedClass> {
        if self.result.unresolved_command_sites.is_empty() {
            return Vec::new();
        }
        (sites.iter().zip(proven))
            .filter_map(|(site, words)| {
                let word = self.class_name_word(site)?;
                let (text, token) = (site.args.get(word)?, site.arg_tokens.get(word)?);
                let namespace = self.command_resolution_namespace(&site.scope_path);
                let names = (words.as_ref())
                    .filter(|words| words.at.contains(&word))
                    .map(|words| HashSet::from([words.args[word].clone()]))
                    .or_else(|| self.values_at(index, text, token.span, config));
                let made = names.map_or_else(
                    || {
                        let (start, end) = crate::text::literal_ends(text, config);
                        let start = match start {
                            "" | "::" => String::new(),
                            start => qualify(&namespace, start),
                        };
                        let end = end.to_owned();
                        Made::Open { start, end }
                    },
                    |names| {
                        Made::Names(names.iter().map(|name| qualify(&namespace, name)).collect())
                    },
                );
                Some(ComputedClass {
                    made,
                    at: site.cmd_tok.span.start(),
                    name_at: token.span.start(),
                })
            })
            .collect()
    }

    /// The argument of `site` that names the class it creates, if the word is
    /// computed.
    fn class_name_word(&self, site: &ProvenSite) -> Option<usize> {
        let head = site.cmd_name.strip_prefix("::").unwrap_or(&site.cmd_name);
        let word = self.created_class_name_word(
            head,
            &site.args,
            &site.arg_tokens,
            &site.scope_path,
            site.cmd_tok,
        )?;
        is_dynamic_word(site.args.get(word)?).then_some(word)
    }

    /// Take back each W123 on a class that one of `classes` may be.
    pub(super) fn settle_w123_computed_classes(
        &mut self,
        classes: &[ComputedClass],
        index: &WordIndex<'_>,
        config: LexerConfig,
    ) {
        if classes.is_empty() {
            return;
        }
        let settled: Vec<(Span, String)> = (self.result.unresolved_command_sites.iter())
            .filter(|(site, name)| {
                self.may_be_a_computed_class(*site, name, classes, (index, config))
            })
            .cloned()
            .collect();
        (self.result.unresolved_command_sites).retain(|site| !settled.contains(site));
        self.result.diagnostics.retain(|found| {
            found.code != DiagCode::W123 || !settled.iter().any(|(site, _)| *site == found.span)
        });
    }

    fn may_be_a_computed_class(
        &self,
        site: Span,
        name: &str,
        classes: &[ComputedClass],
        (index, config): (&WordIndex<'_>, LexerConfig),
    ) -> bool {
        let Some(call) = (self.result.command_invocations.iter())
            .find(|call| call.range == site && !call.is_mathfunc_call)
        else {
            return false;
        };
        let global = [qualify("::", name)];
        let candidates = match &call.resolution_candidates[..] {
            [] => &global[..],
            candidates => candidates,
        };
        candidates.iter().any(|candidate| {
            classes.iter().any(|class| {
                self.is_made_before(class, candidate, site.start())
                    && match &class.made {
                        Made::Names(names) => names.contains(candidate),
                        Made::Open { start, end } => {
                            candidate.len() >= start.len() + end.len()
                                && candidate.starts_with(start.as_str())
                                && candidate.ends_with(end.as_str())
                                && self.is_only_extended(candidate)
                                && !self.is_read_by_the_walk(class.name_at)
                                && self.may_be_given_the_class(
                                    class.name_at,
                                    candidate,
                                    |word, span| {
                                        self.values_at(index, word, span, config).is_none_or(
                                            |names| {
                                                (names.iter()).any(|name| {
                                                    key_tail(name) == key_tail(candidate)
                                                })
                                            },
                                        )
                                    },
                                )
                        }
                    }
            })
        })
    }

    /// Whether the walk has recorded every class that the name word at `at`
    /// creates, as it does for a loop over literal names.
    fn is_read_by_the_walk(&self, at: u32) -> bool {
        !self.result.offset_is_inside_any_definition_body(at)
            && (self.result.all_classes.iter())
                .any(|(name, class)| class.name_span.start() == at && !is_dynamic_word(name))
    }

    /// Whether `class` is created, and not deleted again, before the call of
    /// `name` at `call`, as far as the document's load order says.
    fn is_made_before(&self, class: &ComputedClass, name: &str, call: u32) -> bool {
        let inside = |at| {
            self.result.offset_is_inside_any_definition_body(at)
                && !self.runs_with_class_definition(at)
        };
        let made_at = if inside(class.at) {
            (self.result.enclosing_definition_qualified_name(class.at))
                .and_then(|definition| self.reachable_call_offsets.get(definition).copied())
        } else {
            Some(class.at)
        };
        (inside(call)
            || made_at.is_none_or(|made_at| {
                made_at < call && !self.is_torn_down_between(name, made_at, call)
            }))
            && self.fact_may_be_live_for_call(name, made_at.unwrap_or(class.at), call)
    }

    /// Whether `oo::define` extends the class `name` and nothing creates it
    /// under that name. A spelling close to a class that is created is taken
    /// for a mistake.
    fn is_only_extended(&self, name: &str) -> bool {
        let classes = &self.result.all_classes;
        let tail = key_tail(name);
        classes.get(name).is_some_and(|class| class.via_define)
            && crate::text::suggest_similar(
                tail,
                (classes.iter())
                    .filter(|(known, class)| !class.via_define && !is_dynamic_word(known))
                    .map(|(known, _)| key_tail(known)),
                1,
                crate::text::scaled_max_distance_strict(tail),
            )
            .is_empty()
    }

    /// The values that `text`, the word at `span`, may have.
    fn values_at(
        &self,
        index: &WordIndex<'_>,
        text: &str,
        span: Span,
        config: LexerConfig,
    ) -> Option<HashSet<String>> {
        let (fu, statement, body) = self.place_of(index, span)?;
        let values = self.values_of((fu, statement), text, (config, 0))?;
        let is_written = |(&name, _): (&_, &_)| body && text.contains(fu.ssa.var_name(name));
        (!statement.defs.iter().any(is_written)).then_some(values)
    }

    /// The statement that holds the word at `span`, and whether the word is
    /// in a script that the statement runs in its own frame.
    fn place_of<'u>(
        &self,
        index: &WordIndex<'u>,
        span: Span,
    ) -> Option<(&'u FunctionUnit, &'u SsaStatement, bool)> {
        let at = (span.start(), span.end());
        let statement = |fu: &'u FunctionUnit, id: StatementId| {
            fu.ssa.blocks.get(&id.block)?.statements.get(id.index)
        };
        match (index.words.get(&at), index.barriers.get(&at)) {
            (Some(&(fu, WordAddress::Statement(id, _))), _) | (None, Some(&(fu, id))) => {
                return Some((fu, statement(fu, id)?, false));
            }
            (Some(_), _) => return None,
            (None, None) => {}
        }
        let definition = |at| self.result.enclosing_definition_qualified_name(at);
        let &(_, fu, id) = (index.around.iter())
            .filter(|(around, ..)| around.start() <= at.0 && at.1 <= around.end())
            .min_by_key(|(around, ..)| around.end() - around.start())
            .filter(|(around, ..)| definition(around.start()) == definition(at.0))?;
        Some((fu, statement(fu, id)?, true))
    }

    /// The values that `text`, a word of `statement`, may have, if all of them
    /// are written here. The lattice has none after a class creation, which
    /// may run any code.
    fn values_of(
        &self,
        (fu, statement): Place<'_>,
        text: &str,
        (config, depth): (LexerConfig, u8),
    ) -> Option<HashSet<String>> {
        if depth > MAX_COPIES || text.contains('\\') {
            return None;
        }
        let deeper = (config, depth + 1);
        if let Some((head, args)) = parse_command_substitution_with_config(text, config) {
            let args = (args.iter())
                .map(|arg| {
                    if let Some(braced) =
                        arg.strip_prefix('{').and_then(|arg| arg.strip_suffix('}'))
                    {
                        return Some(braced.to_owned());
                    }
                    let mut values = self.values_of((fu, statement), arg, deeper)?.into_iter();
                    values.next().filter(|_| values.next().is_none())
                })
                .collect::<Option<Vec<_>>>()?;
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            return Some(HashSet::from([self.fold_registry_command(&head, &args)?]));
        }
        let read = |(&variable, &version)| {
            let mut values = HashSet::new();
            for definition in defining_statements(fu, variable, version)? {
                match &definition.statement {
                    Statement::AssignConst { value, .. } => {
                        values.insert(value.clone());
                    }
                    Statement::AssignValue { value, .. } => {
                        values.extend(self.values_of((fu, definition), value, deeper)?);
                    }
                    _ => values.extend(self.loop_values((fu, definition), variable, deeper)?),
                }
            }
            Some((fu.ssa.var_name(variable).to_owned(), values))
        };
        let values: HashMap<_, _> = statement.uses.iter().filter_map(read).collect();
        crate::text::fold_interpolation_set(text, &values, config)
    }

    /// The values that `variable` takes in the loop whose header is given.
    fn loop_values(
        &self,
        (fu, header): Place<'_>,
        variable: Symbol,
        (config, depth): (LexerConfig, u8),
    ) -> Option<HashSet<String>> {
        let Statement::Call {
            args,
            defs,
            tokens: Some(tokens),
            foreach_groups: Some(groups),
            ..
        } = &header.statement
        else {
            return None;
        };
        let name = fu.ssa.var_name(variable);
        let rules = WordValueRules::from_config(&config);
        let (mut first, mut found) = (0, HashSet::new());
        for (at, &size) in groups.iter().enumerate() {
            let list = args.get(at)?;
            let names = defs.get(first..first + size)?;
            first += size;
            if !names.iter().any(|known| known == name) {
                continue;
            }
            let lists = if tokens.argv_kinds.get(at + 1) == Some(&TokenType::Str) {
                HashSet::from([list.clone()])
            } else {
                self.values_of((fu, header), list, (config, depth))?
            };
            for list in lists {
                let values = split_list_values(&list, rules);
                found.extend(
                    (values.into_iter().zip(names.iter().cycle()))
                        .filter_map(|(value, known)| (known == name).then_some(value)),
                );
            }
        }
        (!found.is_empty()).then_some(found)
    }
}
