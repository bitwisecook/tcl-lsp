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
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Command locations (TIP 280), independent of the variable-scope stack.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use tcl_bytecode::{ErrorRegion, ErrorRegionFrame, FunctionAsm, Instruction};
use tcl_core_types::OoId;
use tcl_lexer::{Lexer, SourceMap, Token, TokenType, group_commands};
use tcl_runtime_api::Completion;
use tcl_syntax::text::TclText;
use tcl_syntax::word_rules::WordValueRules;

use crate::interp::{Vm, err_wrong_args, ok};
use crate::value::Value;

/// The physical location at which a script begins. This travels with a
/// definition even if the script that defined it has finished or was renamed
/// with `info script`.
#[derive(Clone, Default)]
pub(crate) struct FrameOrigin {
    pub(crate) file: Option<Rc<[u8]>>,
    pub(crate) line_base: u32,
}

impl FrameOrigin {
    /// Where the element `index` of the list `text`, which starts here, does.
    pub(crate) fn list_element(mut self, text: &str, index: usize) -> Option<Self> {
        let mut body = tcl_syntax::list::find_element(text, 0).ok()??;
        for _ in 0..index {
            body = tcl_syntax::list::find_element(text, body.next).ok()??;
        }
        if !body.literal {
            return None;
        }
        let offset = u32::try_from(body.value.start).ok()?;
        self.line_base = self
            .line_base
            .saturating_add(SourceMap::new(text).position_at(offset).line);
        Some(self)
    }
}

#[derive(Clone, Default)]
pub(crate) enum ScriptFrame {
    #[default]
    Eval,
    Source(FrameOrigin),
    DirectSource(FrameOrigin),
    Procedure {
        origin: Option<FrameOrigin>,
        owner: FrameOwner,
    },
    Uplevel(Option<FrameOrigin>),
    Transparent,
    Substitution {
        first_line: Option<u32>,
        display_file: Option<Rc<[u8]>>,
    },
    /// A substitution in an expression evaluated apart from its command, with
    /// its line in the expression.
    Expression(u32),
    /// A substitution in an expression evaluated apart from its command, whose
    /// place it takes.
    ReplacingExpression,
}

impl From<Option<FrameOrigin>> for ScriptFrame {
    fn from(origin: Option<FrameOrigin>) -> Self {
        origin.map_or(Self::Eval, Self::Source)
    }
}

impl ScriptFrame {
    pub(crate) fn context(
        &self,
        scope: Option<u64>,
        caller: Option<&CommandFrame>,
    ) -> Option<FrameContext> {
        let inherited = caller.map(|frame| &frame.context);
        let mut context = FrameContext {
            owner: inherited
                .filter(|parent| parent.scope == scope)
                .and_then(|parent| parent.owner.clone()),
            scope,
            ..FrameContext::default()
        };
        match self {
            Self::Eval => {}
            Self::ReplacingExpression => context.shared = true,
            Self::Expression(line) => {
                context.origin.line_base = line.saturating_sub(1);
            }
            Self::Source(origin) => context.origin = origin.clone(),
            Self::DirectSource(origin) => {
                context.origin = origin.clone();
                context.direct_source = true;
            }
            Self::Procedure { origin, owner } => {
                context.origin = origin.clone().unwrap_or_default();
                context.owner = Some(owner.clone());
                context.procedure_body = true;
            }
            Self::Uplevel(origin) => {
                context.origin = origin.clone().unwrap_or_default();
                context.owner = inherited.and_then(|parent| parent.owner.clone());
                context.scope = inherited.and_then(|parent| parent.scope);
            }
            Self::Substitution {
                first_line,
                display_file,
            } => {
                if let Some(parent) = inherited {
                    context = parent.clone();
                    context.shared = true;
                }
                if let Some(first_line) = first_line {
                    context.origin.line_base = context
                        .origin
                        .line_base
                        .saturating_add(first_line.saturating_sub(1));
                }
                if let Some(file) = display_file {
                    context.origin.file = Some(Rc::clone(file));
                    context.display_file = Some(Rc::clone(file));
                }
            }
            Self::Transparent => return None,
        }
        Some(context)
    }
}

#[derive(Clone)]
pub(crate) enum FrameOwner {
    Proc(Rc<()>),
    Lambda(Value),
    Method {
        name: String,
        declaring_key: &'static str,
        declaring: OoId,
    },
}

#[derive(Clone, Default)]
pub(crate) struct FrameContext {
    pub(crate) origin: FrameOrigin,
    pub(crate) display_file: Option<Rc<[u8]>>,
    pub(crate) owner: Option<FrameOwner>,
    pub(crate) scope: Option<u64>,
    pub(crate) procedure_body: bool,
    pub(crate) direct_source: bool,
    /// A command substitution or inlined body replaces the preceding
    /// command's location at the same logical depth.
    pub(crate) shared: bool,
}

pub(crate) struct CommandFrame {
    asm: Rc<FunctionAsm>,
    pc: Cell<usize>,
    substitution_paths: RefCell<Vec<Option<Rc<[u8]>>>>,
    // Each activation owns its own location. A long unwind can release one
    // location at a time without recursively dropping the caller chain.
    caller: RefCell<Weak<Self>>,
    pub(crate) context: FrameContext,
    part_of_procedure: bool,
}

/// The inlined bodies around `instruction` that the release evaluates apart
/// from the script holding them, innermost first. `part_of_procedure` is for a
/// script the release compiled into a procedure body.
pub(crate) fn separate_evaluations<'asm>(
    asm: &'asm FunctionAsm,
    instruction: Option<&Instruction>,
    part_of_procedure: bool,
) -> Vec<&'asm ErrorRegion> {
    let Some(span) = instruction.and_then(|instruction| instruction.source_span) else {
        return Vec::new();
    };
    let mut covering: Vec<_> = asm
        .error_regions
        .iter()
        .filter(|region| region.start <= span.start() && span.end() <= region.end)
        .filter(|region| !(region.compiled_in_procedure && part_of_procedure))
        .collect();
    // A deeper body starts later, or starts with its parent and ends sooner.
    covering.sort_by(|a, b| b.start.cmp(&a.start).then(a.end.cmp(&b.end)));
    covering
}

fn is_eval_region(region: &ErrorRegion) -> bool {
    matches!(&region.frame, ErrorRegionFrame::Body(label) if label == "eval")
}

/// Inlined literal `eval` may still be a separate evaluation in C Tcl.
pub(crate) fn inlined_eval_region<'asm>(
    asm: &'asm FunctionAsm,
    instruction: &Instruction,
) -> Option<&'asm ErrorRegion> {
    let span = instruction.source_span?;
    asm.error_regions
        .iter()
        .filter(|region| {
            is_eval_region(region) && region.start <= span.start() && span.end() <= region.end
        })
        .max_by_key(|region| region.start)
}

fn direct_substitutions(instruction: &Instruction) -> impl Iterator<Item = (&str, u32)> {
    let enclosing = instruction.error_info_enclosing();
    enclosing
        .iter()
        .rev()
        .skip(1)
        .map(|(text, line)| (text.as_str(), *line))
        .chain(std::iter::once(instruction.error_info_text()))
        .take(enclosing.len())
}

#[derive(Clone, Copy)]
enum CommandWord {
    Index { index: usize, argc: usize },
    FromEnd(usize),
}

/// What a word of a command's source contributes to its argument vector.
enum ArgvWord<'src> {
    Literal {
        text: Cow<'src, str>,
        start: u32,
    },
    Substituted,
    /// An expansion whose length only its value tells.
    Unknown,
}

fn literal_word<'src>(
    config: tcl_lexer::LexerConfig,
    source_map: &SourceMap<'src>,
    tokens: &[Token],
) -> Option<Cow<'src, str>> {
    let [token] = tokens else {
        return None;
    };
    let inner = source_map.token_text(*token);
    match token.kind {
        TokenType::Str => Some(WordValueRules::from_config(&config).collapse_braced_word(inner)),
        TokenType::Esc => config.read_escapes(inner),
        _ => None,
    }
}

/// The words a literal `{*}` list expands to. The parser splits such a list in
/// place, so each element keeps its position, unless the word or any element
/// needs a backslash read (C's `Tcl_ParseCommand`).
fn expanded_words<'src>(
    source_map: &SourceMap<'src>,
    tokens: &[Token],
) -> Option<Vec<ArgvWord<'src>>> {
    let [token] = tokens else {
        return None;
    };
    let list = source_map.token_text(*token);
    let substitutes = match token.kind {
        TokenType::Str => list.contains("\\\n"),
        TokenType::Esc => list.contains('\\'),
        _ => true,
    };
    if substitutes {
        return None;
    }
    let list_start = token.span.start() + u32::from(token.content_offset);
    let mut words = Vec::new();
    let mut next = 0;
    while let Some(element) = tcl_syntax::list::find_element(list, next).ok()? {
        if !element.literal {
            return None;
        }
        words.push(ArgvWord::Literal {
            start: list_start + u32::try_from(element.value.start).ok()?,
            text: Cow::Borrowed(&list[element.value]),
        });
        next = element.next;
    }
    Some(words)
}

/// `line`, which the instructions of `asm` count, as a line of its body. A
/// procedure compiled with its file counts the file's lines.
pub(crate) fn body_line(asm: &FunctionAsm, line: u32) -> u32 {
    let line = match asm.body_base_line {
        0 => line,
        base => line.saturating_sub(base).saturating_add(1),
    };
    line.max(1)
}

impl CommandFrame {
    pub(crate) fn new(
        asm: Rc<FunctionAsm>,
        context: FrameContext,
        part_of_procedure: bool,
    ) -> Self {
        Self {
            asm,
            pc: Cell::new(0),
            substitution_paths: RefCell::new(Vec::new()),
            caller: RefCell::new(Weak::new()),
            context,
            part_of_procedure,
        }
    }

    pub(crate) fn set_pc(&self, pc: usize, normalise: impl Fn() -> Option<Rc<[u8]>>) {
        let previous = self.pc.replace(pc);
        if !self.context.direct_source {
            return;
        }
        let Some(instruction) = self.instruction() else {
            return;
        };
        let mut paths = self.substitution_paths.borrow_mut();
        // Direct substitutions are emitted inline. The existing enclosing
        // command metadata identifies their logical nesting and exit points.
        let common = self.asm.instructions.get(previous).map_or(0, |prior| {
            if pc <= previous || instruction.source_span != prior.source_span {
                return 0;
            }
            let prior_chain = prior.error_info_enclosing();
            let current_chain = instruction.error_info_enclosing();
            if prior_chain.last() != current_chain.last() {
                return 0;
            }
            direct_substitutions(prior)
                .zip(direct_substitutions(instruction))
                .take_while(|(old, current)| old == current)
                .count()
        });
        paths.truncate(common);
        paths.resize_with(instruction.error_info_enclosing().len(), normalise);
    }

    fn effective_file(&self) -> Option<Rc<[u8]>> {
        self.substitution_paths
            .borrow()
            .last()
            .cloned()
            .flatten()
            .or_else(|| self.context.display_file.clone())
            .or_else(|| self.context.origin.file.clone())
    }

    pub(crate) fn attach(&self, caller: Option<&Rc<Self>>) {
        self.caller
            .replace(caller.map_or_else(Weak::new, Rc::downgrade));
    }

    pub(crate) fn physical_caller(&self) -> Option<Rc<Self>> {
        self.caller.borrow().upgrade()
    }

    fn separate_evaluations(&self) -> Vec<&ErrorRegion> {
        separate_evaluations(&self.asm, self.instruction(), self.part_of_procedure)
    }

    fn instruction(&self) -> Option<&Instruction> {
        self.asm.instructions.get(self.pc.get())
    }

    /// Whether the current command belongs to an inlined body that the release
    /// compiles apart from the script holding it (`if`, a loop, `eval` unless
    /// `eval_runs_directly`).
    pub(crate) fn in_compiled_body(&self, eval_runs_directly: bool) -> bool {
        let in_region = |frame: &Self| {
            separate_evaluations(&frame.asm, frame.instruction(), false)
                .iter()
                .any(|region| !(eval_runs_directly && is_eval_region(region)))
        };
        let shared_caller = |frame: &Self| {
            frame
                .context
                .shared
                .then(|| frame.caller.borrow().upgrade())
                .flatten()
        };
        // A substitution can use a separate activation inside an inlined body.
        in_region(self)
            || std::iter::successors(shared_caller(self), |frame| shared_caller(frame))
                .any(|frame| in_region(&frame))
    }

    /// The operand line of the instruction being executed
    /// ([`Instruction::expression_line`]).
    pub(crate) fn expression_line(&self) -> Option<u32> {
        self.instruction()
            .map(|instruction| instruction.expression_line)
            .filter(|line| *line != 0)
    }

    fn position(&self) -> (&str, u32) {
        let (command, line) = self
            .instruction()
            .map_or(("", 1), Instruction::error_info_text);
        (command, self.reported_line(line))
    }

    fn reported_line(&self, line: u32) -> u32 {
        let line = body_line(&self.asm, line);
        self.context.origin.line_base.saturating_add(line)
    }

    /// `line`, which the frame's instructions count, as a line of its body.
    pub(crate) fn body_line(&self, line: u32) -> u32 {
        body_line(&self.asm, line)
    }

    /// Whether the release runs the frame's current command as code compiled
    /// with the script holding it.
    pub(crate) fn runs_compiled_command(&self) -> bool {
        self.instruction()
            .is_some_and(|at| at.evaluation == tcl_runtime_api::CommandEvaluation::Compiled)
    }

    /// The line of the last of the current command's `argc` words, as
    /// [`Self::argument_line`] counts, where they all are literal.
    pub(crate) fn last_literal_line(
        &self,
        config: tcl_lexer::LexerConfig,
        argc: usize,
    ) -> Option<u32> {
        (1..argc)
            .try_fold(0, |_, index| self.literal_word_line(config, index, argc))
            .map(|line| self.body_line(line))
    }

    pub(crate) fn literal_argument_at_index(
        &self,
        config: tcl_lexer::LexerConfig,
        index: usize,
        argc: usize,
    ) -> Option<FrameOrigin> {
        self.literal_word_location(config, CommandWord::Index { index, argc }, None)
    }

    /// Locate a script's literal argument in the current command. Use the
    /// shared lexer to recover word positions from the retained command
    /// spelling. An expanded or substituted word carries no literal location.
    pub(crate) fn literal_argument(
        &self,
        config: tcl_lexer::LexerConfig,
        from_end: usize,
        value: &Value,
    ) -> Option<FrameOrigin> {
        self.literal_word_location(config, CommandWord::FromEnd(from_end), Some(value))
    }

    /// Where the current command starts.
    pub(crate) fn command_origin(&self) -> Option<FrameOrigin> {
        let file = self.effective_file()?;
        let (_, line) = self.position();
        Some(FrameOrigin {
            line_base: line.saturating_sub(1),
            file: Some(file),
        })
    }

    fn literal_word_location(
        &self,
        config: tcl_lexer::LexerConfig,
        position: CommandWord,
        value: Option<&Value>,
    ) -> Option<FrameOrigin> {
        let file = self.effective_file()?;
        let (_, line) = self.position();
        let line_offset = self.literal_word_lines(config, position, value)?;
        Some(FrameOrigin {
            line_base: line.saturating_add(line_offset).saturating_sub(1),
            file: Some(file),
        })
    }

    /// The line the word at `index` of the `argc` words of the current command
    /// starts on, as its instructions count lines: the command's own line
    /// where the word is no literal.
    pub(crate) fn argument_line(
        &self,
        config: tcl_lexer::LexerConfig,
        index: usize,
        argc: usize,
    ) -> u32 {
        self.literal_word_line(config, index, argc)
            .unwrap_or_else(|| self.command_line())
    }

    /// [`Self::argument_line`] for a word that is a literal.
    pub(crate) fn literal_word_line(
        &self,
        config: tcl_lexer::LexerConfig,
        index: usize,
        argc: usize,
    ) -> Option<u32> {
        let word = CommandWord::Index { index, argc };
        let lines = self.literal_word_lines(config, word, None)?;
        Some(self.command_line().saturating_add(lines))
    }

    fn command_line(&self) -> u32 {
        self.instruction()
            .map_or(1, |instruction| instruction.error_info_text().1.max(1))
    }

    /// The lines of the current command ahead of a literal word of it.
    fn literal_word_lines(
        &self,
        config: tcl_lexer::LexerConfig,
        position: CommandWord,
        value: Option<&Value>,
    ) -> Option<u32> {
        let (command, _) = self.position();
        let tokens = Lexer::with_config(command, config).tokenise_all().ok()?;
        let grouped = group_commands(&tokens, command, config);
        let [entry] = grouped.as_slice() else {
            return None;
        };
        let source_map = SourceMap::new(command);
        let words: Vec<_> = entry
            .words
            .iter()
            .flat_map(|word| {
                let tokens = &tokens[word.tokens.clone()];
                if word.expand {
                    return expanded_words(&source_map, tokens)
                        .unwrap_or_else(|| vec![ArgvWord::Unknown]);
                }
                vec![literal_word(config, &source_map, tokens).map_or(
                    ArgvWord::Substituted,
                    |text| ArgvWord::Literal {
                        text,
                        start: word.span.start(),
                    },
                )]
            })
            .collect();
        let known =
            |words: &[ArgvWord]| !words.iter().any(|word| matches!(word, ArgvWord::Unknown));
        let from_end = match position {
            CommandWord::Index { index, argc } => argc.checked_sub(index + 1)?,
            CommandWord::FromEnd(from_end) => from_end,
        };
        // A literal word has a known argv slot if every expansion between it
        // and either end of the command has a known length.
        let index = match position {
            CommandWord::Index { index, .. } if known(words.get(..=index)?) => index,
            _ => {
                let index = words.len().checked_sub(from_end + 1)?;
                if !known(&words[index..]) {
                    return None;
                }
                index
            }
        };
        let ArgvWord::Literal { text, start } = &words[index] else {
            return None;
        };
        if value.is_some_and(|value| text.as_ref() != value.to_str().as_ref()) {
            return None;
        }
        Some(source_map.position_at(*start).line)
    }

    /// The frame's dictionary. `evaluation` selects the command around one of
    /// [`Self::separate_evaluations`] instead of the current command.
    fn value(&self, vm: &Vm, evaluation: Option<usize>) -> Value {
        let evaluations = self.separate_evaluations();
        let (command, line) = evaluation
            .and_then(|index| evaluations.get(index))
            .map_or_else(
                || self.position(),
                |region| {
                    (
                        region.cmd_text.as_str(),
                        self.reported_line(region.cmd_line),
                    )
                },
            );
        let file = self.effective_file();
        let kind = match (file.as_ref(), self.context.procedure_body) {
            (Some(_), _) => "source",
            (None, true) => "proc",
            (None, false) => "eval",
        };
        let mut words = vec![
            Value::string("type"),
            Value::string(kind),
            Value::string("line"),
            Value::int(i64::from(line)),
        ];
        if let Some(file) = file {
            words.extend([
                Value::string("file"),
                Value::text(TclText::from_bytes(file.to_vec())),
            ]);
        }
        words.extend([Value::string("cmd"), Value::string(command)]);
        match &self.context.owner {
            Some(FrameOwner::Proc(identity)) => {
                if let Some(name) = vm.procedure_command_name(identity) {
                    words.extend([Value::string("proc"), Value::string(format!("::{name}"))]);
                }
            }
            Some(FrameOwner::Lambda(lambda)) => {
                words.extend([Value::string("lambda"), lambda.clone()]);
            }
            Some(FrameOwner::Method {
                name,
                declaring_key,
                declaring,
            }) => {
                words.extend([
                    Value::string("method"),
                    Value::string(name.as_str()),
                    Value::string(*declaring_key),
                    Value::string(crate::cmd_oo::display_oo(vm, *declaring)),
                ]);
            }
            None => {}
        }
        if let Some(level) = self
            .context
            .scope
            .and_then(|scope| vm.frame_distance(scope))
        {
            words.extend([
                Value::string("level"),
                Value::int(i64::try_from(level).unwrap_or(i64::MAX)),
            ]);
        }
        Value::list(words)
    }
}

pub(crate) fn info_frame(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let mut frames = Vec::new();
    let mut current = vm.command_frame.clone();
    let mut replaced = false;
    while let Some(frame) = current {
        if !replaced {
            frames.push((Rc::clone(&frame), None));
        }
        let evaluations = frame.separate_evaluations().len();
        frames.extend((0..evaluations).map(|index| (Rc::clone(&frame), Some(index))));
        replaced = frame.context.shared;
        current = frame.physical_caller();
    }
    let depth = i64::try_from(frames.len().max(1)).unwrap_or(i64::MAX);
    match args {
        [] => ok(Value::int(depth)),
        [number] => {
            let release = vm.runtime_version();
            let number_value = match tcl_cmd_core::index::read_c_int(vm, number, release) {
                Ok(n) => i64::from(n),
                Err(error) => return vm.cmd_error(error),
            };
            let distance = if number_value > 0 {
                depth - number_value
            } else {
                -number_value
            };
            if distance >= depth || distance < 0 {
                return vm.cmd_error(tcl_cmd_core::frame::bad_level(&number.to_str()));
            }
            let result = usize::try_from(distance)
                .ok()
                .and_then(|index| frames.get(index));
            ok(result.map_or_else(
                || Value::list(vec![Value::string("type"), Value::string("precompiled")]),
                |(frame, evaluation)| frame.value(vm, *evaluation),
            ))
        }
        _ => err_wrong_args("info frame ?number?"),
    }
}
