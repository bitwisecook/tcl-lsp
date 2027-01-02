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

//! W210 in the bodies of definitions that a braced argument holds.
//!
//! `ext {proc f y {return $y}}` passes a script to a procedure, which may run
//! it in its own frame, so its names count as reads at the call. The body of
//! `f` has a frame of its own: what it reads is judged there (#3855).

use tcl_lexer::{Span, TokenType};
use tcl_registry::definer::{DefinitionBodyGrammar, MemberEffect, MemberKind};
use tcl_registry::{ArgRole, CommandRegistry};

use super::read_verdict::Read;
use super::spellings_of;
use crate::analyser::diagnostics::BodyFrame;
use crate::analyser::state::Analyser;
use crate::interprocedural::ModuleProcedures;
use crate::segmenter::SegmentedCommand;

/// How many scripts in scripts are followed.
const MAX_DEPTH: usize = 32;

/// A definition that a command makes.
struct Definition {
    params: String,
    /// The argument that holds the parameters, and the one with the body; the
    /// same for a lambda.
    places: (usize, usize),
    body: Span,
}

/// Where a name stands.
enum Place {
    /// In the parameters of a definition.
    Params,
    /// In the body of this one.
    Body(Definition),
}

impl Analyser {
    /// Whether the statement names the variable only in definitions that a
    /// braced argument holds, each of which binds it before it reads it.
    pub(super) fn only_where_a_definition_binds_it(&self, read: &Read<'_>) -> bool {
        let Some(text) = self.source.get(read.span.as_range()) else {
            return false;
        };
        let mut bodies: Vec<Definition> = Vec::new();
        for (at, _) in spellings_of(text, read.name) {
            let at = read.span.start() + u32::try_from(at).unwrap_or(u32::MAX);
            match self.definition_around(at, read.span) {
                None => return false,
                Some(Place::Params) => {}
                Some(Place::Body(definition)) => {
                    if bodies.iter().all(|known| known.body != definition.body) {
                        bodies.push(definition);
                    }
                }
            }
        }
        !bodies.is_empty()
            && (bodies.iter()).all(|definition| self.binds_what_it_reads(definition, read.name))
    }

    /// The innermost definition in `script` that has `at` in its parameters or
    /// its body.
    fn definition_around(&self, at: u32, script: Span) -> Option<Place> {
        let holds = |span: Span| span.start() <= at && at < span.end();
        let mut found = None;
        let mut script = script;
        for _ in 0..MAX_DEPTH {
            let mut commands = Vec::new();
            self.commands_in(script, 0, &mut commands);
            commands.retain(|command| holds(command.span));
            commands.sort_by_key(|command| {
                std::cmp::Reverse(command.span.end() - command.span.start())
            });
            let mut next = None;
            for command in &commands {
                let Some(index) = (command.arg_tokens().iter()).position(|token| holds(token.span))
                else {
                    continue;
                };
                let definition = self.definition_made_by(command, index);
                let braced = command.arg_tokens()[index].kind == TokenType::Str;
                next = braced.then(|| command.arg_tokens()[index].span);
                match definition {
                    Some(definition) if holds(definition.body) => {
                        next = Some(definition.body);
                        found = Some(Place::Body(definition));
                    }
                    Some(definition) if definition.places.0 == index => {
                        found = Some(Place::Params);
                        next = None;
                    }
                    _ => {}
                }
            }
            match next {
                Some(inner) if inner != script => script = inner,
                _ => break,
            }
        }
        found
    }

    /// The definition that `command` makes, with its parameters or its body in
    /// the argument `index`.
    fn definition_made_by(&self, command: &SegmentedCommand, index: usize) -> Option<Definition> {
        let registry = self.registry.as_deref()?;
        let at = command.span.start();
        let head = (self.head_identities.head_words(command.name(), at)).resolved;
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let token = *command.arg_tokens().get(index)?;
        if (registry.arg_indices_for_role(head, &args, ArgRole::LambdaLiteral)).contains(&index) {
            let lambda = crate::lambda_literal::split_lambda_literal(&self.source, token)?;
            return Some(Definition {
                params: self.source.get(lambda.params.as_range())?.to_owned(),
                places: (index, index),
                body: lambda.body?,
            });
        }
        let params = registry.arg_indices_for_role(head, &args, ArgRole::ParamList);
        let bodies = registry.arg_indices_for_role(head, &args, ArgRole::Body);
        let places = match (params.first(), bodies.first()) {
            (Some(&params), Some(&body)) => (params, body),
            _ => self.member_places(command)?,
        };
        (places.0 == index || places.1 == index).then_some(())?;
        Some(Definition {
            params: (*args.get(places.0)?).to_owned(),
            places,
            body: command.arg_tokens().get(places.1)?.span,
        })
    }

    /// The arguments of `command` that hold the parameters and the body of a
    /// member (`method`, `self method`, `oo::define C method`).
    fn member_places(&self, command: &SegmentedCommand) -> Option<(usize, usize)> {
        let registry = self.registry.as_deref()?;
        let words = &command.texts;
        let slots = |grammar: &DefinitionBodyGrammar, mut keyword: usize| {
            loop {
                let member = grammar.member_named(words.get(keyword)?, None)?;
                if member.kind == MemberKind::Wrapper {
                    keyword += 1;
                    continue;
                }
                let MemberEffect::Callable {
                    params_slot: Some(params),
                    body_slot: Some(body),
                    ..
                } = member.effect
                else {
                    return None;
                };
                return Some((keyword + usize::from(params), keyword + usize::from(body)));
            }
        };
        let at = command.span.start();
        let head = (self.head_identities.head_words(command.name(), at)).resolved;
        if let Some(grammar) = registry.get(head).and_then(|spec| spec.definition_body) {
            return slots(grammar, 2);
        }
        (registry.command_names())
            .filter_map(|name| registry.get(name)?.definition_body)
            .find_map(|grammar| slots(grammar, 0))
    }

    /// Whether `definition`, as a procedure, never reads `name` unset.
    fn binds_what_it_reads(&self, definition: &Definition, name: &str) -> bool {
        let (Some(registry), Some(body)) = (
            self.registry.clone(),
            self.source.get(definition.body.as_range()),
        ) else {
            return false;
        };
        let body = body.strip_prefix('{').unwrap_or(body);
        let source = format!("proc definition {{{}}} {{{body}}}\n", definition.params);
        let mut inner = Self::new();
        inner.registry = Some(registry.clone());
        inner.context.clone_from(&self.context);
        inner.profile = self.profile;
        inner.unit_profile = self.unit_profile;
        let unit = inner
            .build_diagnostic_unit(&source, &registry)
            .with_interprocedural(&registry, self.unit_profile);
        inner.source = source;
        let module = ModuleProcedures::of_unit(&unit, &registry);
        let (Some(function), Some(procedure)) = (
            unit.procedures.get("::definition"),
            unit.ir_module.procedures.get("::definition"),
        ) else {
            return false;
        };
        let array = name.split('(').next().unwrap_or(name);
        if array != name && procedure.params.iter().any(|param| param == array)
            || self.destroys(definition.body, name, &registry)
        {
            return false;
        }
        let reads = inner.with_read_frame(
            function,
            BodyFrame::Procedure(procedure),
            (&std::collections::HashSet::new(), Some(&module)),
            &super::GuardCache::default(),
            |analyser, frame| analyser.first_absent_reads(function, frame),
        );
        !reads.contains_key(name)
    }

    /// Whether a command of the script at `body` unsets `name`.
    fn destroys(&self, body: Span, name: &str, registry: &CommandRegistry) -> bool {
        let mut commands = Vec::new();
        self.commands_in(body, 0, &mut commands);
        commands.iter().any(|command| {
            super::destroys_variable(Some(registry), command.name())
                && command.args().iter().any(|word| word == name)
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::analyser::Analyser;

    const EXT: &str = "proc ext d {eval $d}\nproc in {n d} {namespace eval $n $d}\n\
                       proc def {c d} {oo::define $c $d}\noo::class create C\n";

    /// The names that W210 reports, the same from the whole document and per
    /// item.
    fn unset(call: &str) -> Vec<String> {
        let source = format!("{EXT}{call}\n");
        let whole = Analyser::new().analyse(&source, "tcl9.0");
        let items = Analyser::new().analyse_per_item(&source, "tcl9.0");
        assert_eq!(items, whole, "per item, for:\n{source}");
        let found = (whole.diagnostics.iter()).filter(|found| found.code.as_str() == "W210");
        let mut names: Vec<String> = found
            .filter_map(|found| found.message.split('\'').nth(1).map(str::to_owned))
            .collect();
        names.sort();
        names
    }

    /// #3855; tclsh 9.0 runs each, and what it defines.
    #[test]
    fn a_definition_in_a_passed_script_binds_its_own_names() {
        for call in [
            "ext {proc f y {return $y}}",
            "ext {proc f {{y 1} args} {set z $y; return $z$args}}",
            "ext {proc f {} {foreach {a b} {1 2} {append r $a$b}; return $r}}",
            "ext {if 1 {proc f y {return ${y}}}}",
            "ext {apply {y {puts $y}} 1}",
            "ext {namespace eval n {proc f y {return $y}}}",
            "ext {oo::class create D {constructor y {puts $y}; method m x {return $x}}}",
            "ext {oo::define C method f y {return $y}}",
            "proc g {} {ext {proc f y {return $y}}}",
            "in n {proc f y {return $y}}",
            "def C {self method f args {return $args}}",
            "def C {self {method f y {return $y}}}",
            "def C {private method f y {return $y}; constructor z {puts $z}}",
        ] {
            assert_eq!(unset(call), [""; 0], "{call}");
        }
    }

    /// tclsh 9.0: `can't read …`, at once or when the definition is called.
    #[test]
    fn a_name_that_the_definition_reads_unset_stays_reported() {
        for (call, names) in [
            ("ext {puts $q}", &["q"][..]),
            ("ext {proc f {} {return $nope}}", &["nope"]),
            ("ext {proc f y {return $y}; puts $y}", &["y"]),
            ("ext {proc f {} {return $y}; proc g y {return $y}}", &["y"]),
            ("ext {proc f y {proc g z {return $y$z}}}", &["y"]),
            ("ext {proc f y {return $y$z}}", &["z"]),
            (
                "ext {proc f {} {if {[clock seconds]} {set z 1}; return $z}}",
                &["z"],
            ),
            ("ext {proc f y {unset y; return $y}}", &["y"]),
            ("ext {proc f y {return $y(a)}}", &["y(a)"]),
            ("ext {apply {{} {puts $nope}}}", &["nope"]),
            ("def C {method f y {return $nope}}", &["nope"]),
            ("def C {destructor {puts $nope}}", &["nope"]),
        ] {
            assert_eq!(unset(call), names, "{call}");
        }
    }
}
