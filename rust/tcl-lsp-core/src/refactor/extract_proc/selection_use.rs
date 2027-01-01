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

//! What the selection reads and writes, command by command.
//!
//! The walk follows the registry's argument roles through every script that
//! runs in the selection's own frame. A read is an input unless an assignment
//! that has certainly run already covers it: one in the same body, further up.

use std::collections::BTreeSet;

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_compiler::signature_scan::arity::is_variadic_formal_name;
use tcl_lexer::TokenType;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::word_rules::WordValueRules;

use super::super::frame_use::{
    base_name, escaped_references, is_plain_word, runs_built_script, words_of,
};
use super::super::{FrameWalk, command_span_offsets, frame_traits, variable_reference_spans};

/// One use of a variable, and where it happens.
struct Use {
    name: String,
    at: u32,
}

/// An assignment and the stretch of the selection it certainly covers.
struct Binding {
    name: String,
    from: u32,
    to: u32,
}

/// The variables a selection uses.
#[derive(Default)]
pub(super) struct SelectionUse {
    /// `$name` references that ask for the value.
    reads: Vec<Use>,
    /// `$name` text in a braced word of a command the registry doesn't know,
    /// which may be data.
    possible_reads: Vec<Use>,
    /// Uses that need the variable itself: a name word that is read, an array,
    /// and the target of a command that keeps or removes the old value.
    cells: Vec<Use>,
    /// Every name the selection assigns.
    pub(super) written: BTreeSet<String>,
    /// Plain words given to commands that may take them as variable names.
    pub(super) handed_over: BTreeSet<String>,
    /// The words of braced arguments of such commands, which may be scripts.
    pub(super) script_words: BTreeSet<String>,
    /// Whether the selection calls a command the registry doesn't know, which
    /// can change a global variable.
    pub(super) calls_unknown: bool,
    /// The words of commands that keep a script for later or let one run
    /// (`after 1 {set v 1}`, `vwait v`), which reach global variables.
    pub(super) deferred: BTreeSet<String>,
    bindings: Vec<Binding>,
}

impl SelectionUse {
    /// The names read before the selection has certainly set them.
    pub(super) fn inputs(&self) -> BTreeSet<&str> {
        self.uncovered(&self.reads)
    }

    /// [`Self::inputs`] for the text that may be data.
    pub(super) fn possible_inputs(&self) -> BTreeSet<&str> {
        self.uncovered(&self.possible_reads)
    }

    /// The names whose variable, and not only its value, comes from outside.
    pub(super) fn outer_cells(&self) -> BTreeSet<&str> {
        self.uncovered(&self.cells)
    }

    fn uncovered<'a>(&self, uses: &'a [Use]) -> BTreeSet<&'a str> {
        uses.iter()
            .filter(|it| {
                !self
                    .bindings
                    .iter()
                    .any(|b| b.name == it.name && (b.from..b.to).contains(&it.at))
            })
            .map(|it| it.name.as_str())
            .collect()
    }
}

/// Walks the selected commands.
pub(super) struct SelectionWalk<'a> {
    pub(super) source: &'a str,
    pub(super) registry: &'a CommandRegistry,
    pub(super) walk: &'a FrameWalk,
    pub(super) analysis: &'a AnalysisResult,
    pub(super) word_rules: WordValueRules,
    pub(super) uses: SelectionUse,
}

impl SelectionWalk<'_> {
    /// Fold `command`, in a script that ends at `script_end`, into the uses.
    pub(super) fn visit(
        &mut self,
        command: &SegmentedCommand,
        script_end: u32,
        depth: u32,
    ) -> Result<(), String> {
        let head = command.name();
        if head.contains(['$', '[', '{']) {
            return Err(format!(
                "the command head `{head}` is computed at run time, so which \
                 variables the command reads and writes is unknown"
            ));
        }
        if crate::references::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            return Err("the selection nests too deeply to check".to_owned());
        }
        let regions = self.walk.same_frame_regions(self.source, command);
        self.reject_built_scripts(command, &regions)?;
        self.record_text(command, &regions);
        self.record_names(command, script_end)?;
        self.record_captures(command, &regions)?;
        self.record_words(command);
        self.record_deferred(command);
        for (start, end) in regions {
            let (Some(text), Ok(from), Ok(to)) = (
                self.source.get(start..end),
                u32::try_from(start),
                u32::try_from(end),
            ) else {
                continue;
            };
            for inner in self.walk.segment(text, from) {
                if !inner.name().is_empty() {
                    self.visit(&inner, to, depth + 1)?;
                }
            }
        }
        Ok(())
    }

    /// Refuse text that runs in this frame but is only complete at run time.
    fn reject_built_scripts(
        &self,
        command: &SegmentedCommand,
        regions: &[(usize, usize)],
    ) -> Result<(), String> {
        let head = command.name();
        let args = arguments(command);
        let bytes = self.source.as_bytes();
        let quoted_script = regions
            .iter()
            .any(|(start, _)| bytes.get(*start) == Some(&b'"'));
        let built_template = self
            .registry
            .substitutions_performed(head, &args)
            .is_some_and(|kinds| kinds.variables || kinds.commands)
            && command.argv.last().is_some_and(|token| {
                bytes.get(token.span.start() as usize) != Some(&b'{')
                    && args.last().is_some_and(|word| word.contains(['$', '[']))
            });
        if quoted_script || built_template || runs_built_script(command, self.registry) {
            return Err(format!(
                "'{head}' runs text that is put together at run time, so which \
                 variables it reads and writes is unknown"
            ));
        }
        Ok(())
    }

    /// Record the `$name` references `command` substitutes itself. The scripts
    /// in `regions` are visited on their own.
    fn record_text(&mut self, command: &SegmentedCommand, regions: &[(usize, usize)]) {
        let known = self.registry.get(command.name()).is_some();
        let substituted = self.substituted_braced_words(command);
        let mut holes = offsets(regions);
        holes.extend(offsets(
            &self.walk.frame_shifted_regions(self.source, command),
        ));
        holes.extend(self.braced_operands(command));
        let mut data = Vec::new();
        for (index, token) in command.argv.iter().enumerate() {
            let word = (token.span.start(), token.span.end());
            if token.kind != TokenType::Str
                || self.source.as_bytes().get(word.0 as usize) != Some(&b'{')
                || substituted.contains(&index)
            {
                continue;
            }
            if known {
                holes.push(word);
            } else {
                data.push(word);
            }
        }
        for name in escaped_references(command, self.registry, self.walk.config) {
            self.record_reference(&name, false, command.span.start(), true);
        }
        let certain: Vec<(u32, u32)> = holes.iter().chain(&data).copied().collect();
        let (start, end) = command_span_offsets(self.source, command);
        self.scan(start, end, &certain, true);
        for (start, end) in data {
            self.scan(start, end, &holes, false);
        }
    }

    /// The braced operands of the expressions of `command`, which are text:
    /// `$x eq {$q}` doesn't read `q`.
    fn braced_operands(&self, command: &SegmentedCommand) -> Vec<(u32, u32)> {
        let args = arguments(command);
        let expressions = self
            .registry
            .arg_indices_for_role(command.name(), &args, ArgRole::Expr);
        let mut operands = Vec::new();
        for token in expressions
            .into_iter()
            .filter_map(|index| command.argv.get(index + 1))
        {
            let start = token.span.start() + 1;
            let text = self.source.get(token.span.as_range());
            let Some(text) = text.and_then(|word| word.strip_prefix('{')) else {
                continue;
            };
            let parts = tcl_lexer::tokenise_expr_for_profile(text, self.walk.dialect);
            let braced = parts.iter().filter(|part| part.text.starts_with('{'));
            operands.extend(braced.map(|part| {
                let at = |offset: u32| start + offset;
                (at(part.start), at(part.end) + 1)
            }));
        }
        operands
    }

    /// The braced words of `command` in which it substitutes variables itself:
    /// its expressions, and the template of a `subst`.
    fn substituted_braced_words(&self, command: &SegmentedCommand) -> Vec<usize> {
        let head = command.name();
        let args = arguments(command);
        let variables = tcl_compiler::value_transfer::literal_template_plan(
            self.registry,
            head,
            &args,
            |index| super::super::source_word(self.source, command, &args, index),
        )
        .map_or_else(
            || {
                self.registry
                    .substitutions_performed(head, &args)
                    .is_some_and(|kinds| kinds.variables)
            },
            |plan| plan.kinds.variables,
        );
        if variables {
            return (1..command.argv.len()).collect();
        }
        self.registry
            .arg_indices_for_role(head, &args, ArgRole::Expr)
            .into_iter()
            .map(|index| index + 1)
            .collect()
    }

    fn scan(&mut self, start: u32, end: u32, holes: &[(u32, u32)], certain: bool) {
        for (from, to) in super::outside_holes(start, end, holes) {
            let rest = self.source.get(from as usize..).unwrap_or("");
            let len = (to - from) as usize;
            // The span of a command can end inside a name such as `${a{b}c}`.
            let line = rest
                .get(len..)
                .and_then(|after| after.find('\n'))
                .map_or(rest.len(), |at| len + at);
            let text = rest.get(..line).unwrap_or(rest);
            for (name, at, close) in variable_reference_spans(text, self.walk.config) {
                if at >= len {
                    break;
                }
                let at = from.saturating_add(u32::try_from(at).unwrap_or(0));
                let element =
                    text.as_bytes().get(close) == Some(&b'(') && !text[..close].ends_with('}');
                self.record_reference(&name, element, at, certain);
            }
        }
    }

    fn record_reference(&mut self, name: &str, element: bool, at: u32, certain: bool) {
        let (base, index) = base_name(name);
        // A qualified name resolves without the frame.
        if !base.contains("::") {
            let it = Use {
                name: base.to_owned(),
                at,
            };
            match (certain, element || index.is_some()) {
                (true, true) => self.uses.cells.push(it),
                (true, false) => self.uses.reads.push(it),
                (false, _) => self.uses.possible_reads.push(it),
            }
        }
    }

    /// Record the words that name variables, by the registry's roles.
    fn record_names(&mut self, command: &SegmentedCommand, script_end: u32) -> Result<(), String> {
        let head = command.name();
        let args = arguments(command);
        let (start, end) = command_span_offsets(self.source, command);
        for index in self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::VarRead)
        {
            let Some(word) = args.get(index) else {
                continue;
            };
            let name = base_name(word).0;
            literal_name(head, name)?;
            if !name.contains("::") {
                self.uses.cells.push(Use {
                    name: name.to_owned(),
                    at: start,
                });
            }
        }
        let traits = frame_traits(command, self.registry);
        let is_set = self.registry.get(head).and_then(|spec| spec.lowering_hook)
            == Some(LoweringHookId::Set);
        let assigns = (is_set || traits.contains(Traits::UNCONDITIONAL_VARIABLE_WRITE))
            && !traits.intersects(Traits::READS_BEFORE_WRITE.union(Traits::DESTROYS_VARIABLE));
        for index in self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::VarWrite)
        {
            let Some(name) = args.get(index) else {
                continue;
            };
            if !assigns && !name.contains("::") {
                self.uses.cells.push(Use {
                    name: (*name).to_owned(),
                    at: start,
                });
            }
            let covers = if assigns {
                (end, script_end)
            } else {
                (end, end)
            };
            self.record_write(head, name, covers)?;
        }
        // The names of a loop are bound from its body on; the list it goes
        // through still reads the variable outside.
        let body = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body)
            .first()
            .and_then(|index| command.argv.get(index + 1))
            .map_or(end, |token| token.span.start());
        for index in self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::LoopVarList)
        {
            let Some(word) = args.get(index) else {
                continue;
            };
            // A word that is no list is an error in the document.
            for name in self.word_rules.split_list(word).unwrap_or_default() {
                self.record_write(head, &name, (body, end))?;
            }
        }
        Ok(())
    }

    /// Record the variables a case list fills before the action it selects
    /// runs. With no match it leaves them alone.
    fn record_captures(
        &mut self,
        command: &SegmentedCommand,
        regions: &[(usize, usize)],
    ) -> Result<(), String> {
        let head = command.name();
        let args = arguments(command);
        let (_, end) = command_span_offsets(self.source, command);
        let actions = offsets(regions)
            .into_iter()
            .map(|(start, _)| start)
            .min()
            .unwrap_or(end);
        for index in self
            .registry
            .case_action_bindings(head, &args)
            .unwrap_or_default()
        {
            if let Some(name) = args.get(index) {
                self.record_write(head, name, (actions, end))?;
            }
        }
        Ok(())
    }

    fn record_write(&mut self, head: &str, name: &str, covers: (u32, u32)) -> Result<(), String> {
        literal_name(head, name)?;
        if name.contains('(') {
            return Err(format!(
                "'{head}' writes to the array element `{name}`; carrying an \
                 array element back to the caller needs more than the scalar \
                 `upvar` protocol this transform uses"
            ));
        }
        if !name.contains("::") {
            self.uses.written.insert(name.to_owned());
            self.uses.bindings.push(Binding {
                name: name.to_owned(),
                from: covers.0,
                to: covers.1,
            });
        }
        Ok(())
    }

    fn record_deferred(&mut self, command: &SegmentedCommand) {
        if frame_traits(command, self.registry)
            .intersects(Traits::DEFERS_BODY.union(Traits::RUNS_EVENT_HANDLERS))
        {
            let (start, end) = command_span_offsets(self.source, command);
            let text = self.source.get(start as usize..end as usize);
            let words = text
                .unwrap_or_default()
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|word| !word.is_empty());
            self.uses.deferred.extend(words.map(ToOwned::to_owned));
        }
    }

    /// Record the plain words a command outside the registry may use as names
    /// of variables in this frame. A procedure of this document says which of
    /// its parameters are.
    fn record_words(&mut self, command: &SegmentedCommand) {
        if self.registry.get(command.name()).is_some() {
            return;
        }
        self.uses.calls_unknown = true;
        let candidates = crate::definition::definitions_of_called_proc(
            self.analysis,
            self.source,
            command.name(),
            command.span.start(),
            self.registry,
        );
        for proc_def in &candidates {
            self.uses
                .handed_over
                .extend(proc_def.caller_frame_literals.keys().cloned());
        }
        for (index, word) in command.args().iter().enumerate() {
            let taken = candidates.is_empty()
                || candidates.iter().any(|proc_def| {
                    proc_def.params_computed
                        || proc_def
                            .params
                            .get(index)
                            .or_else(|| proc_def.params.last())
                            .is_some_and(|param| {
                                is_variadic_formal_name(&param.name)
                                    || proc_def.caller_frame_params.contains(&param.name)
                            })
                });
            // A script may run in this frame: `do {set t 2}`.
            if command.arg_tokens()[index].kind == TokenType::Str {
                self.uses.script_words.extend(words_of(word));
            }
            let name = base_name(word).0;
            // A qualified name resolves without the frame.
            if taken && is_plain_word(name) && !name.contains("::") {
                self.uses.handed_over.insert(name.to_owned());
            }
        }
    }
}

fn arguments(command: &SegmentedCommand) -> Vec<&str> {
    command.args().iter().map(String::as_str).collect()
}

fn offsets(regions: &[(usize, usize)]) -> Vec<(u32, u32)> {
    regions
        .iter()
        .filter_map(|(start, end)| Some((u32::try_from(*start).ok()?, u32::try_from(*end).ok()?)))
        .collect()
}

/// Refuse a variable whose name is only known at run time.
fn literal_name(head: &str, name: &str) -> Result<(), String> {
    if name.contains(['$', '[']) {
        return Err(format!(
            "'{head}' uses a variable whose name is computed (`{name}`), so \
             the extraction cannot tell which variable that is"
        ));
    }
    Ok(())
}
