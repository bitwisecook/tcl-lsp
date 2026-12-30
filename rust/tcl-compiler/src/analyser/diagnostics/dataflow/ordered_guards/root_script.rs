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

//! Whether a script in another frame may leave a global name unset
//! (`uplevel #0 {foreach a {} {}}`), and whether a procedure reaches the
//! variables of its caller only by the names it is given.

use super::{
    ArgRole, Call, ClauseTiming, Existence, FunctionUnit, FxHashSet, Guards, Rc, SegmentedCommand,
    Span, Unspelled, Uses, base, command_args, command_subst_texts_with_config, containers,
    identities, is_braced, is_constraint_name, mentions, qualify, spellings_in,
};
use crate::analyser::diagnostics::considered_blocks;
use crate::analyser::diagnostics::helpers::{UndefSuppressionSemantics, build_undef_suppression};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;

/// A script the index holds no writers of.
#[derive(Clone)]
pub(super) struct Unindexed {
    pub text: String,
    /// It is a lambda's body, not a script of the frame it reaches.
    pub lambda: bool,
}

impl Guards<'_> {
    /// Whether the script that `command` runs in the root frame may leave the
    /// global `name` as unset as it was.
    pub(super) fn command_may_leave(&self, fu: &FunctionUnit, span: Span, name: &str) -> bool {
        let commands = self.commands(self.slice(span), 0);
        let [command] = commands.as_slice() else {
            return false;
        };
        let namespace = self.namespace_of(command);
        self.elsewhere_script(command)
            .is_some_and(|script| self.may_leave(fu, script, (true, &namespace), (span, name)))
    }

    /// The same, of a script the index holds no writers of.
    pub(super) fn unindexed_may_leave(
        &self,
        fu: &FunctionUnit,
        script: &Unindexed,
        (command, name): (Span, &str),
    ) -> bool {
        self.may_leave(fu, &script.text, (!script.lambda, "::"), (command, name))
    }

    /// Whether `script`, of `command`, may leave the global `name` unset where
    /// it runs in a `namespace` of the `root` frame or, if not in that, in a
    /// lambda's.
    fn may_leave(
        &self,
        fu: &FunctionUnit,
        script: &str,
        (root, namespace): (bool, &str),
        (command, name): (Span, &str),
    ) -> bool {
        let Some(script) = self.in_root(script, (root, namespace), name, 0) else {
            return false;
        };
        // The solver knows a global by its bare name.
        let script = with_bare(&script, name);
        let Some(script) = self.with_constants(&script, command) else {
            return false;
        };
        // A loop is taken to run, unless it is known not to, and a write in
        // brackets to happen.
        let doubtful = self.is_doubtful(&script, name, 0);
        let solver = (&fu.cfg, self.registry);
        let place = name.trim_start_matches(':');
        let caught_here = self.index().caught.contains(&command);
        let script = if caught_here { caught(&script) } else { script };
        if caught_here || self.catches(command) {
            return !fu.cfg.rebound_builtins.may_be_named_in(&script)
                && self.may_leave_when_caught(&script, name.trim_start_matches(':'));
        }
        !fu.cfg.rebound_builtins.may_be_named_in(&script)
            && match crate::certain_writes::existence_after(&script, place, solver) {
                Existence::Unbound => true,
                Existence::MayBound => !doubtful,
                Existence::Bound(_) | Existence::Pending => false,
            }
    }

    /// Whether `command` holds one that runs a script in another frame inside a
    /// `catch`.
    fn catches(&self, command: Span) -> bool {
        let mut caught = self.index().caught.iter();
        caught.any(|inner| command.as_range().contains(&(inner.start() as usize)))
    }

    /// Whether `script`, which has a `catch`, may leave `name` unset: what a
    /// document of that alone says of a read behind it.
    fn may_leave_when_caught(&self, script: &str, name: &str) -> bool {
        let source = format!("{script}\nlist ${{{name}}}");
        let unit = self
            .analyser
            .build_diagnostic_unit(&source, self.registry)
            .top_level;
        let considered = considered_blocks(&unit);
        let indices = build_undef_suppression(
            &unit,
            &considered,
            true,
            &std::collections::HashSet::default(),
            UndefSuppressionSemantics {
                dialect: Some(self.analyser.analysis_context().context().authoring_query()),
                registry: Some(self.registry),
                rules: self.analyser.word_rules(),
                module: None,
            },
        );
        let Some(symbol) = unit.ssa.var_symbol(name) else {
            return false;
        };
        let read = source.rfind("list ").and_then(|at| u32::try_from(at).ok());
        unit.ssa.blocks.iter().any(|(&block, body)| {
            let mut statements = body.statements.iter();
            let reads = |entry: &crate::ssa::SsaStatement| {
                Some(entry.statement.span().start()) == read && entry.uses.contains_key(&symbol)
            };
            let Some(at) = statements
                .position(reads)
                .filter(|_| considered.contains(&block))
            else {
                return false;
            };
            let version = body.statements[at].uses[&symbol];
            let key = (name.to_owned(), version);
            let undefined = version == 0
                || indices.killed.contains(&key)
                || (indices.can_undef.contains(&key)
                    && !indices.after_loop_defined(&key, unit.cfg.block_name(block)));
            undefined
                && !matches!(
                    unit.sccp.existence_before(block, at, symbol),
                    Some(Existence::Bound(_))
                )
        })
    }

    /// `script`, of `command`, after the document's writes of the constants it
    /// reads, or `None` where one is not all that writes the variable.
    fn with_constants(&self, script: &str, command: Span) -> Option<String> {
        let index = self.index();
        let mut whole = String::new();
        for read in names_read(script) {
            let (name, _) = identities(read, true, "::");
            let mut writers = index.writers(&name).filter(|&id| {
                let at = index.definers[id].start() as usize;
                !command.as_range().contains(&at) && !index.is_local(index.definers[id].scope)
            });
            let Some(id) = writers.next() else {
                continue;
            };
            let definer = &index.definers[id];
            let constant = |id: usize| {
                let text = self.slice(index.definers[id].command);
                !text.contains(['$', '['])
            };
            let sole = writers.next();
            if !constant(id)
                && sole.is_none_or(|id| !constant(id))
                && writers.all(|id| !constant(id))
            {
                continue;
            }
            if sole.is_some()
                || !definer.is_sure()
                || !definer.overwrites
                || definer.loops
                || definer.start() > command.start()
            {
                return None;
            }
            whole.push_str(self.slice(definer.command));
            whole.push('\n');
        }
        whole.push_str(script);
        Some(whole)
    }

    /// Whether `script` has a loop or a bracket that spells `name`.
    fn is_doubtful(&self, script: &str, name: &str, depth: u32) -> bool {
        !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            && self.commands(script, 0).iter().any(|command| {
                let args = command_args(command);
                let head = command.texts.first();
                let loops = head.is_some_and(|head| {
                    let never = self.never_run(self.registry.get(head), head, &args);
                    let plan = self.registry.clause_plan(head, &args);
                    plan.is_some_and(|plan| {
                        plan.clauses.iter().any(|clause| {
                            let body = clause.operand(ArgRole::Body);
                            clause.timing == ClauseTiming::PerIteration
                                && body.is_some_and(|body| !never.contains(&body))
                        })
                    })
                });
                (loops && args.iter().any(|text| mentions(text, name)))
                    || (self.bracketed(command).iter()).any(|script| mentions(script, name))
                    || self
                        .scripts_in(command)
                        .iter()
                        .any(|script| self.is_doubtful(script, name, depth + 1))
            })
    }

    /// The scripts among the words of `command`, and in their brackets.
    fn scripts_in(&self, command: &SegmentedCommand) -> Vec<String> {
        let Some(head) = command.texts.first() else {
            return Vec::new();
        };
        let args = command_args(command);
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        bodies
            .iter()
            .filter_map(|&index| Some((index, *args.get(index)?)))
            .flat_map(|(index, body)| match self.case_list(head, &args) {
                Some((list, case)) if list == index => self.clause_scripts(body, &case),
                _ => vec![body.to_owned()],
            })
            .chain(self.bracketed(command))
            .collect()
    }

    /// The scripts in brackets in the words of `command` other than its
    /// scripts.
    fn bracketed(&self, command: &SegmentedCommand) -> Vec<String> {
        let config = self.analyser.lexer_config();
        let args = command_args(command);
        let bodies = command.texts.first().map_or_default(|head| {
            self.registry
                .arg_indices_for_role(head, &args, ArgRole::Body)
        });
        args.iter()
            .enumerate()
            .filter(|(index, _)| !bodies.contains(index))
            .flat_map(|(_, text)| command_subst_texts_with_config(text, config))
            .collect()
    }

    /// What `script` runs in the root frame, as one script, or `None` where a
    /// command that may concern `name` is not of a known form.
    fn in_root(
        &self,
        script: &str,
        (root, namespace): (bool, &str),
        name: &str,
        depth: u32,
    ) -> Option<String> {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return None;
        }
        let mut found = String::new();
        for command in self.commands(script, 0) {
            let text = script.get(command.span.as_range())?;
            if !mentions(text, name) {
                // It may still end the script.
                if root {
                    found.push_str(text);
                    found.push('\n');
                }
            } else if let Some(inner) = self.elsewhere_script(&command) {
                let inside = self.namespace_of(&command);
                found.push_str(&self.in_root(inner, (true, &inside), name, depth + 1)?);
            } else if !self.reaches_beyond(&command, depth) {
                keep_known(text, (root, namespace), name, &mut found)?;
            } else {
                let inner = self.caught_script(&command, name)?;
                let inner = self.in_root(inner, (root, namespace), name, depth + 1)?;
                found.push_str(&caught(&inner));
            }
        }
        Some(found)
    }

    /// The one braced script a `catch`, `command`, runs, if nothing else of it
    /// concerns `name`.
    fn caught_script<'t>(&self, command: &'t SegmentedCommand, name: &str) -> Option<&'t str> {
        let head = command.texts.first()?;
        let args = command_args(command);
        let [body] = self.protected(self.registry.get(head), head, &args)[..] else {
            return None;
        };
        let mut others = args.iter().enumerate().filter(|&(at, _)| at != body);
        match self.bodies(command)?.as_slice() {
            &[script] if !others.any(|(_, text)| mentions(text, name)) => Some(script),
            _ => None,
        }
    }

    /// The one braced script `command` runs in another frame of the document's
    /// own level.
    fn elsewhere_script<'t>(&self, command: &'t SegmentedCommand) -> Option<&'t str> {
        let head = command.texts.first()?;
        if !self.runs_elsewhere(head, &command_args(command)) {
            return None;
        }
        match self.bodies(command)?.as_slice() {
            &[script] => Some(script),
            _ => None,
        }
    }

    /// The namespace the script of `command` runs in: a frame the command
    /// selects is the root one.
    fn namespace_of(&self, command: &SegmentedCommand) -> Rc<str> {
        let root = Rc::from("::");
        let args = command_args(command);
        self.inner_namespace(&root, &command.texts[0], &args)
    }

    /// Whether `command`, or a script in it, does what the solver does not
    /// follow: links a variable, runs a script in another frame or at another
    /// time, or gives a handler's variable a value.
    fn reaches_beyond(&self, command: &SegmentedCommand, depth: u32) -> bool {
        let Some(head) = command.texts.first() else {
            return false;
        };
        let args = command_args(command);
        let has = |role| {
            let words = self.registry.arg_indices_for_role(head, &args, role);
            !words.is_empty()
        };
        let plan = self.registry.clause_plan(head, &args);
        let iterates = plan.as_ref().is_some_and(|plan| {
            let mut clauses = plan.clauses.iter();
            clauses.any(|clause| clause.timing == ClauseTiming::PerIteration)
        });
        MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            || self.runs_elsewhere(head, &args)
            || self.links(command).0
            || has(ArgRole::CommandPrefix)
            || has(ArgRole::OpaqueScript)
            || (has(ArgRole::Body)
                && plan.is_none()
                && (has(ArgRole::VarWrite)
                    || self.registry.case_invocation(head, &args, None).is_none()))
            || (has(ArgRole::LoopVarList) && !iterates)
            || self.scripts_in(command).iter().any(|script| {
                let commands = self.commands(script, 0);
                let mut commands = commands.iter();
                commands.any(|command| self.reaches_beyond(command, depth + 1))
            })
    }

    /// Whether `call`, of `uses`, may only write variables of its caller that
    /// it is given by name, and the global `name` is not among them.
    pub(super) fn is_given_others(&self, call: &Call, uses: &Uses, name: &str) -> bool {
        let given: Vec<_> = (uses.passed.iter())
            .filter(|passed| passed.call == *call)
            .collect();
        let own = |name: &str| qualify(&call.0, name.trim_start_matches(':'));
        // A bare name in a namespace's script creates no global.
        let creates = |given: &Uses, name: &str| {
            given.names.contains(name)
                && (uses.shifts_frame || *call.0 == *"::" || !given.names.contains(&own(name)))
        };
        let called = self.index().called(call);
        !given.is_empty()
            && !given
                .iter()
                .any(|to| !to.literal || containers(name).any(|name| creates(&to.given, name)))
            && !called.is_empty()
            && called.into_iter().all(|id| {
                self.linked_beside_parameters(id)
                    .is_some_and(|linked| !containers(name).any(|name| linked.contains(name)))
            })
    }

    /// The variables of its caller that the procedure `head`, called at `at`
    /// with the words `given`, may use, if its text shows them all.
    pub(in super::super) fn names_reached(
        &self,
        head: &str,
        at: u32,
        given: &[&str],
    ) -> Option<Vec<String>> {
        let call = (self.namespace_at(at), head.to_owned());
        let mut names: Vec<String> = given.iter().map(|name| (*name).to_owned()).collect();
        for id in self.index().called(&call) {
            let linked = self.linked_beside_parameters(id)?;
            names.extend(linked.iter().map(|name| base(name)[2..].to_owned()));
        }
        Some(names)
    }

    /// The names the procedure `id` links, if it reaches its caller only by
    /// these and by links to what a parameter names.
    fn linked_beside_parameters(&self, id: usize) -> Option<FxHashSet<String>> {
        let index = self.index();
        let definer = &index.definers[id];
        let uses = self.span_uses(
            definer.command,
            super::Skip::Defined,
            true,
            &definer.namespace,
        );
        let commands = self.commands(self.slice(definer.command), 0);
        let [command] = commands.as_slice() else {
            return None;
        };
        let bodies = self.bodies(command);
        let (Some(params), Some([body])) = (command.texts.get(2), bodies.as_deref()) else {
            return None;
        };
        let rules = super::WordValueRules::of_profile(self.registry.profile());
        let parameters: Vec<String> = rules
            .split_list_tolerant(params)
            .iter()
            .map(|word| word.clone().into_owned())
            .collect();
        // A default is not given, and `#0` is not the caller's level.
        let defaults = parameters
            .iter()
            .any(|word| word.contains(char::is_whitespace));
        if command.texts.len() != 4 || !is_braced(command, 3) || defaults || body.contains('#') {
            return None;
        }
        // Nothing but a `$` names the parameter, so it holds what it was given.
        let is_given = |word: &str| {
            let Some(name) = word.strip_prefix('$') else {
                return false;
            };
            let braced = name
                .strip_prefix('{')
                .and_then(|name| name.strip_suffix('}'));
            let name = braced.unwrap_or(name);
            parameters.iter().any(|parameter| parameter == name)
                && spellings_in(body, name).next().is_none()
        };
        let known = !uses.shifts_frame
            && uses.unspelled != Unspelled::Written
            && !uses.commands.iter().any(|call| self.reaches_caller(call))
            && index
                .links
                .iter()
                .filter(|(link, _)| {
                    definer
                        .command
                        .as_range()
                        .contains(&(link.start() as usize))
                })
                .flat_map(|(_, names)| names)
                .all(|name| is_constraint_name(name) || is_given(name));
        known.then(|| uses.linked.clone())
    }
}

/// How a script spells a global: only bare, only as `::name`, or otherwise.
enum Spelling {
    Bare,
    Global,
    Mixed,
}

fn spelling_of(text: &str, name: &str) -> Spelling {
    let tail = base(name).trim_start_matches(':');
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (mut bare, mut global, mut other) = (false, false, false);
    for (at, _) in text.match_indices(tail) {
        let before = &text[..at];
        if before.ends_with(part) || text[at + tail.len()..].starts_with(part) {
            continue;
        }
        match before.strip_suffix("::") {
            Some(before) if before.ends_with(|c| part(c) || c == ':') => other = true,
            Some(_) => global = true,
            None => bare = true,
        }
    }
    match (bare, global, other) {
        (_, false, false) => Spelling::Bare,
        (false, true, false) => Spelling::Global,
        _ => Spelling::Mixed,
    }
}

/// `script` with `::name` spelled `name`.
fn with_bare(script: &str, name: &str) -> String {
    let tail = base(name).trim_start_matches(':');
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    let mut bare = String::new();
    let mut from = 0;
    for (at, spelled) in script.match_indices(&format!("::{tail}")) {
        let end = at + spelled.len();
        if !script[..at].ends_with(part) && !script[end..].starts_with(part) {
            bare.push_str(&script[from..at]);
            from = at + 2;
        }
    }
    bare + &script[from..]
}

/// The names that a `$` reads anywhere in `script`, once each.
fn names_read(script: &str) -> FxHashSet<&str> {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    script
        .split('$')
        .skip(1)
        .filter_map(|text| match text.strip_prefix('{') {
            Some(braced) => braced.split_once('}').map(|(name, _)| name),
            None => text.split(|c| !part(c)).next(),
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// `script` run by a `catch`.
fn caught(script: &str) -> String {
    format!("catch {{{script}\n}}\n")
}

/// Add `text`, a command that spells `name`, to what runs in the root frame.
fn keep_known(
    text: &str,
    (root, namespace): (bool, &str),
    name: &str,
    found: &mut String,
) -> Option<()> {
    // A bare name in a namespace's script creates no global.
    let kept = root
        && (namespace == "::"
            || match spelling_of(text, name) {
                Spelling::Bare => false,
                Spelling::Global => true,
                Spelling::Mixed => return None,
            });
    if kept {
        found.push_str(text);
        found.push('\n');
    }
    Some(())
}
