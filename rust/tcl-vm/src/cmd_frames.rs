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

//! Command locations (TIP 280), independent of the variable-scope stack.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use tcl_bytecode::{ErrorRegion, ErrorRegionFrame, FunctionAsm, Instruction};
use tcl_core_types::OoId;
use tcl_lexer::{Lexer, SourceMap, Token, TokenType, group_commands};
use tcl_runtime_api::Completion;
use tcl_syntax::word_rules::WordValueRules;

use crate::command::{ProcDef, completion_from_cmd_error, native_wrong_args};
use crate::interp::{Vm, ok};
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
    pub(crate) fn list_body(mut self, text: &str) -> Option<Self> {
        let first = tcl_syntax::list::find_element(text, 0).ok()??;
        let body = tcl_syntax::list::find_element(text, first.next).ok()??;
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
    /// A list run as one command, without being read as a script.
    List {
        command: Value,
        uplevel: bool,
    },
    Source(FrameOrigin),
    DirectSource(FrameOrigin),
    Procedure {
        origin: Option<FrameOrigin>,
        owner: FrameOwner,
    },
    Uplevel(Option<FrameOrigin>),
    Transparent,
    /// A script whose release shows it instead of the frame running it.
    InPlaceOfCaller,
    Substitution {
        first_line: Option<u32>,
        display_file: Option<Rc<[u8]>>,
    },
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
            Self::Eval | Self::InPlaceOfCaller => {}
            Self::List { command, uplevel } => {
                context.command = Some(command.clone());
                if *uplevel {
                    context.owner = inherited.and_then(|parent| parent.owner.clone());
                    context.scope = inherited.and_then(|parent| parent.scope);
                }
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
    Proc(Rc<ProcDef>),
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
    /// The command of a frame that runs one list, not a script.
    command: Option<Value>,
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
    /// The current command's literal scripts, once one was looked for.
    literal_scripts: RefCell<Option<LiteralScripts>>,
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

/// Inlined literal `eval` may still be a separate evaluation in C Tcl.
pub(crate) fn inlined_eval_region<'asm>(
    asm: &'asm FunctionAsm,
    instruction: &Instruction,
) -> Option<&'asm ErrorRegion> {
    let span = instruction.source_span?;
    asm.error_regions
        .iter()
        .filter(|region| {
            matches!(&region.frame, ErrorRegionFrame::Body(label) if label == "eval")
                && region.start <= span.start()
                && span.end() <= region.end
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
        TokenType::Esc => Some(tcl_lexer::backslash_subst_in(inner, config.escapes)),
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

/// The literal scripts of the command at `pc`, each with its file line.
struct LiteralScripts {
    pc: usize,
    lines: Vec<(String, u32)>,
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
            literal_scripts: RefCell::new(None),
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

    pub(crate) fn in_inlined_eval(&self) -> bool {
        let in_region = |frame: &Self| {
            frame
                .instruction()
                .and_then(|instruction| inlined_eval_region(&frame.asm, instruction))
                .is_some()
        };
        let shared_caller = |frame: &Self| {
            frame
                .context
                .shared
                .then(|| frame.caller.borrow().upgrade())
                .flatten()
        };
        // A substitution can use a separate activation inside an inlined eval.
        in_region(self)
            || std::iter::successors(shared_caller(self), |frame| shared_caller(frame))
                .any(|frame| in_region(&frame))
    }

    fn position(&self) -> (&str, u32) {
        let (command, line) = self
            .instruction()
            .map_or(("", 1), Instruction::error_info_text);
        (command, self.reported_line(line))
    }

    fn reported_line(&self, line: u32) -> u32 {
        let line = if self.asm.body_base_line == 0 {
            line
        } else {
            line.saturating_sub(self.asm.body_base_line)
                .saturating_add(1)
        };
        self.context.origin.line_base.saturating_add(line.max(1))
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

    fn literal_word_location(
        &self,
        config: tcl_lexer::LexerConfig,
        position: CommandWord,
        value: Option<&Value>,
    ) -> Option<FrameOrigin> {
        let file = self.effective_file()?;
        let (command, line) = self.position();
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
        let line_offset = source_map.position_at(*start).line;
        Some(FrameOrigin {
            line_base: line.saturating_add(line_offset).saturating_sub(1),
            file: Some(file),
        })
    }

    /// Locate a script the current command was given literally, as a word or
    /// as an element of its last word (`switch`). A loop asks each time round.
    fn literal_script(&self, config: tcl_lexer::LexerConfig, script: &str) -> Option<FrameOrigin> {
        let pc = self.pc.get();
        let mut located = self.literal_scripts.borrow_mut();
        if located.as_ref().is_none_or(|scripts| scripts.pc != pc) {
            *located = Some(LiteralScripts {
                pc,
                lines: self.literal_lines(config).unwrap_or_default(),
            });
        }
        let line = located
            .as_ref()?
            .lines
            .iter()
            .find_map(|(text, line)| (text == script).then_some(*line))?;
        Some(FrameOrigin {
            line_base: line.saturating_sub(1),
            file: self.effective_file(),
        })
    }

    /// The literal arguments of the current command and the literal elements
    /// of its last one, each with the file line it starts on.
    fn literal_lines(&self, config: tcl_lexer::LexerConfig) -> Option<Vec<(String, u32)>> {
        self.effective_file()?;
        let (command, line) = self.position();
        let tokens = Lexer::with_config(command, config).tokenise_all().ok()?;
        let grouped = group_commands(&tokens, command, config);
        let [entry] = grouped.as_slice() else {
            return None;
        };
        let source_map = SourceMap::new(command);
        let line_at = |start: u32| line.saturating_add(source_map.position_at(start).line);
        let arguments = || {
            entry
                .words
                .iter()
                .skip(1)
                .filter(|word| !word.expand)
                .map(|word| (word, &tokens[word.tokens.clone()]))
        };
        let mut lines: Vec<_> = arguments()
            .filter_map(|(word, tokens)| {
                let text = literal_word(config, &source_map, tokens)?;
                Some((text.into_owned(), line_at(word.span.start())))
            })
            .collect();
        let elements = arguments()
            .next_back()
            .and_then(|(_, tokens)| expanded_words(&source_map, tokens))
            .unwrap_or_default();
        lines.extend(elements.iter().filter_map(|element| match element {
            ArgvWord::Literal { text, start } => Some((text.to_string(), line_at(*start))),
            _ => None,
        }));
        Some(lines)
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
                        region.cmd_text.try_text().unwrap_or_default(),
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
                Value::from_native_string_bytes(file.to_vec()),
            ]);
        }
        words.extend([
            Value::string("cmd"),
            self.context
                .command
                .clone()
                .unwrap_or_else(|| Value::string(command)),
        ]);
        match &self.context.owner {
            Some(FrameOwner::Proc(procedure)) => {
                if let Some(name) = vm.procedure_command_name(procedure) {
                    let name = tcl_syntax::naming::root_unrooted_key_bytes(name.as_bytes());
                    words.extend([Value::string("proc"), Value::from_native_string_bytes(name)]);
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
                    Value::from_native_string_bytes(crate::cmd_oo::live_display_name(
                        vm, *declaring,
                    )),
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

impl Vm {
    /// Run `evaluate`, the script it runs placed at `frame`.
    pub(crate) fn evaluating_at<R>(
        &mut self,
        frame: ScriptFrame,
        evaluate: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.pending.script_frame = Some(frame);
        let result = evaluate(self);
        self.pending.script_frame = None;
        result
    }

    /// The present name of the command `declaration` defines, `None` once the
    /// command is deleted or redefined.
    fn procedure_command_name(
        &self,
        declaration: &Rc<ProcDef>,
    ) -> Option<tcl_core_types::NameBytes> {
        self.procedure_key(declaration)
            .map(|key| self.command_sidecar_display_bytes(&key))
    }

    pub(crate) fn literal_body_location(&self, body: &Value) -> Option<FrameOrigin> {
        self.literal_argument_location(0, body)
    }

    pub(crate) fn literal_argument_location(
        &self,
        from_end: usize,
        value: &Value,
    ) -> Option<FrameOrigin> {
        self.command_frame
            .as_ref()?
            .literal_argument(self.lexer_config(), from_end, value)
    }

    pub(crate) fn direct_source_frame_active(&self) -> bool {
        self.command_frame
            .as_ref()
            .is_some_and(|frame| frame.context.direct_source)
    }

    pub(crate) fn direct_literal_body_location(&self, body: &Value) -> Option<FrameOrigin> {
        let frame = self.command_frame.as_ref()?;
        self.evaluates_words_directly(frame)
            .then(|| frame.literal_argument(self.lexer_config(), 0, body))
            .flatten()
    }

    /// Where a control command's literal `script` stands, when the command is
    /// evaluated straight from a file.
    pub(crate) fn control_script_location(&self, script: &Value) -> ScriptFrame {
        self.command_frame
            .as_ref()
            .filter(|frame| self.evaluates_words_directly(frame))
            .and_then(|frame| frame.literal_script(self.lexer_config(), &script.to_str()))
            .into()
    }

    /// Whether the frame's current command is evaluated straight from a file.
    /// Only such a command publishes the locations of its literal words.
    fn evaluates_words_directly(&self, frame: &CommandFrame) -> bool {
        if !frame.context.direct_source {
            return false;
        }
        let eval_runs_directly = tcl_registry::release_compilation::evaluates_script_directly(
            self.runtime_version(),
            "eval",
            1,
        );
        eval_runs_directly || !frame.in_inlined_eval()
    }

    /// Locate a script an active call received as a literal argument, however
    /// many variables have carried it since (C's `TclArgumentGet`). The value
    /// must be the argument itself: equal text has no location.
    pub(crate) fn forwarded_literal_location(&self, script: &Value) -> Option<FrameOrigin> {
        std::iter::successors(self.command_frame.clone(), |frame| frame.physical_caller())
            .filter(|frame| frame.context.procedure_body)
            .find_map(|body| {
                let caller = body
                    .physical_caller()
                    .filter(|caller| self.evaluates_words_directly(caller))?;
                let from_end = self
                    .frame_arguments(body.context.scope?)?
                    .iter()
                    .rev()
                    .position(|argument| argument.is_same_object(script))?;
                caller.literal_argument(self.lexer_config(), from_end, script)
            })
    }

    /// The path of the script being read, as `file normalize` gives it.
    pub(crate) fn normalised_script_filename(&self) -> Option<Rc<[u8]>> {
        let name = self.current_script();
        if name.is_empty() {
            return None;
        }
        let host = self.host_rc();
        let path = tcl_cmd_core::path::normalize(
            name.as_bytes(),
            self.runtime_version(),
            host.env(),
            host.filesystem(),
        );
        Some(path.map_or_else(|_| Rc::from(name.as_bytes()), Rc::from))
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
            let number_value = match tcl_syntax::value::ValueOps::as_c_int(vm, number) {
                Ok(n) => i64::from(n),
                Err(error) => return completion_from_cmd_error(vm, error.into()),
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
        _ => native_wrong_args(vm, "info frame ?number?"),
    }
}
