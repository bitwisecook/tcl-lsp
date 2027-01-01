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
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::{Rc, Weak};

use tcl_bytecode::{ErrorRegion, ErrorRegionFrame, FunctionAsm, Instruction};
use tcl_core_types::OoId;
use tcl_lexer::{Lexer, LexerConfig, SourceMap, Token, TokenType, group_commands};
use tcl_runtime_api::{CommandEvaluation, Completion};
use tcl_syntax::folded_lines::FoldedLines;
use tcl_syntax::text::TclText;
use tcl_syntax::word_rules::WordValueRules;

use crate::interp::{Vm, err_wrong_args, ok};
use crate::recent::Recent;
use crate::value::Value;

/// The physical location at which a script begins. This travels with a
/// definition even if the script that defined it has finished or was renamed
/// with `info script`.
#[derive(Clone, Default)]
pub(crate) struct FrameOrigin {
    pub(crate) file: Option<Rc<[u8]>>,
    pub(crate) line_base: u32,
    /// Whether a script of no file counts the lines of a procedure's body.
    pub(crate) in_procedure: bool,
    pub(crate) folds: Option<FoldedScript>,
}

/// A script that lost lines to its collapsed line continuations.
#[derive(Clone)]
pub(crate) struct FoldedScript {
    text: Rc<str>,
    lines: FoldedLines,
}

impl FoldedScript {
    /// The script the braced word `raw` holds.
    fn of_braced_word(rules: WordValueRules, raw: &str) -> Option<Self> {
        Some(Self {
            lines: FoldedLines::of_braced_word(raw.as_bytes(), rules.brace)?,
            text: rules.collapse_braced_word(raw).into(),
        })
    }

    /// Where `command`, on the collapsed `line`, starts, looking from `from`:
    /// the start of the line where it is not there.
    fn locate(&self, line: u32, command: &str, from: usize) -> usize {
        let line = usize::try_from(line).map_or(0, |line| line.saturating_sub(1));
        let start = self
            .text
            .match_indices('\n')
            .nth(line.wrapping_sub(1))
            .map_or(0, |(at, _)| at + 1);
        let end = self.text[start..]
            .find('\n')
            .map_or(self.text.len(), |length| start + length);
        let from = from.clamp(start, end);
        self.text
            .get(from..)
            .and_then(|rest| rest.find(command))
            .map(|at| from + at)
            .filter(|at| *at <= end)
            .unwrap_or(start)
    }

    fn before(&self, offset: usize) -> u32 {
        u32::try_from(self.lines.before(offset)).unwrap_or(u32::MAX)
    }

    fn within(&self, range: std::ops::Range<usize>) -> Option<Self> {
        let text = self.text.get(range.clone())?;
        Some(Self {
            lines: self.lines.within(range)?,
            text: text.into(),
        })
    }
}

/// The folded lines of the literal words of the scripts evaluated directly, by
/// the word's text: C keeps them with the value, so they follow it into a
/// variable and the `eval` of that variable.
#[derive(Default)]
pub(crate) struct FoldedLiterals {
    noted: bool,
    /// The scripts whose words are noted.
    scripts: Recent<(u64, usize, bool), ()>,
    lines: RefCell<Recent<(u64, usize), FoldedLines>>,
}

impl FoldedLiterals {
    fn key(text: &str) -> (u64, usize) {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        (hasher.finish(), text.len())
    }

    /// Note the literal words of `script`. One compiled from 8.6 keeps nothing
    /// of the literals in its substitutions.
    pub(crate) fn note(
        &mut self,
        script: &str,
        profile: &tcl_dialect::DialectProfile,
        evaluation: CommandEvaluation,
    ) {
        if !script.contains("\\\n") {
            return;
        }
        // 8.5 evaluates the script of an `eval` word by word as well.
        let evaluates_directly = profile.vm_runtime_version < tcl_dialect::TclVersion::V8_6;
        let substitutions = evaluates_directly || evaluation == CommandEvaluation::Direct;
        let (hash, length) = Self::key(script);
        let script_key = (hash, length, substitutions);
        if self.scripts.get(&script_key).is_some() {
            return;
        }
        self.scripts.insert(script_key, ());
        let config = LexerConfig::from_grammar(profile.grammar);
        let rules = WordValueRules::from_config(&config);
        let mut scripts = vec![script];
        while let Some(script) = scripts.pop() {
            let Ok(tokens) = Lexer::with_config(script, config).tokenise_all() else {
                continue;
            };
            let source_map = SourceMap::new(script);
            let mut after_eval = false;
            for token in &tokens {
                let raw = source_map.token_text(*token);
                match token.kind {
                    TokenType::Str => {
                        let Some(folded) = FoldedScript::of_braced_word(rules, raw) else {
                            continue;
                        };
                        self.noted = true;
                        let key = Self::key(&folded.text);
                        self.lines.get_mut().insert(key, folded.lines);
                        if after_eval && evaluates_directly {
                            scripts.push(raw);
                        }
                    }
                    TokenType::Cmd if substitutions => scripts.push(raw),
                    TokenType::Esc => after_eval = raw == "eval",
                    _ => {}
                }
            }
        }
    }

    pub(crate) fn keep(&mut self, script: &FoldedScript) {
        self.noted = true;
        let key = Self::key(&script.text);
        self.lines.get_mut().insert(key, script.lines.clone());
    }

    /// The origin of `script`, which counts its own lines, if it folded any.
    pub(crate) fn origin(&self, script: &str) -> Option<FrameOrigin> {
        if !self.noted {
            return None;
        }
        Some(FrameOrigin {
            folds: Some(FoldedScript {
                lines: self.lines.borrow_mut().get(&Self::key(script))?,
                text: script.into(),
            }),
            ..FrameOrigin::default()
        })
    }
}

impl FrameOrigin {
    /// The origin of a script that counts its own lines.
    pub(crate) fn relative(self) -> Self {
        Self {
            folds: self.folds,
            ..Self::default()
        }
    }

    /// Where a definition given here places its body: C keeps the position in
    /// a file only.
    pub(crate) fn of_definition(self) -> Self {
        if self.file.is_some() {
            self
        } else {
            self.relative()
        }
    }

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
        if let Some(folds) = self.folds.take() {
            self.line_base = self
                .line_base
                .saturating_add(folds.before(body.value.start));
            self.folds = folds.within(body.value);
        }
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
    /// A script compiled with the command around it.
    Substitution {
        place: Option<FrameOrigin>,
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
                context.origin.in_procedure = true;
                context.owner = Some(owner.clone());
                context.procedure_body = true;
            }
            Self::Uplevel(origin) => {
                context.origin = origin.clone().unwrap_or_default();
                context.owner = inherited.and_then(|parent| parent.owner.clone());
                context.scope = inherited.and_then(|parent| parent.scope);
            }
            Self::Substitution {
                place,
                display_file,
            } => {
                if let Some(parent) = inherited {
                    context = parent.clone();
                    context.shared = true;
                }
                if let Some(place) = place {
                    context.origin = place.clone();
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
    /// Whether the release evaluates the script of an `eval` directly, so that
    /// an inlined one of no file counts its own lines.
    eval_runs_directly: bool,
}

/// Where a frame's command is written.
struct CommandPlace {
    line: u32,
    /// Where it starts in the script, one with folded lines.
    at: Option<usize>,
    /// Whether a script of no file counts a procedure's lines there.
    in_procedure: bool,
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

/// The `switch` arm among the bodies `around` a command that an `eval` which
/// runs directly evaluates, where a list holds the arms: no place in the script
/// is known for the element of a list.
fn list_arm_in_direct_eval<'asm>(around: &[&'asm ErrorRegion]) -> Option<&'asm ErrorRegion> {
    let eval = around.iter().position(|region| is_eval_region(region))?;
    let arm = around[..eval].last()?;
    let ErrorRegionFrame::Line(_) = &arm.frame else {
        return None;
    };
    let words = tcl_syntax::list::split_list(&arm.cmd_text).ok()?;
    let strings = words.iter().skip(1).filter(|word| !word.starts_with('-'));
    (strings.count() == 2).then_some(*arm)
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
        /// The word inside its braces or quotes.
        inner: std::ops::Range<usize>,
    },
    Substituted,
    /// An expansion whose length only its value tells.
    Unknown,
}

/// A literal word of a command, its offsets counted from the command.
struct LiteralWord {
    line: u32,
    start: usize,
    inner: std::ops::Range<usize>,
    /// The lines the word itself folds.
    folds: Option<FoldedScript>,
}

/// The last word of `command`, which has no escape in it, where that is `value`
/// in braces.
fn last_braced_word(command: &str, value: &str) -> Option<LiteralWord> {
    let ahead = command.strip_suffix('}')?.strip_suffix(value)?;
    let ahead = ahead.strip_suffix('{')?;
    let braces = |brace: char| value.matches(brace).count();
    if !ahead.ends_with([' ', '\t', '\n']) || braces('{') != braces('}') {
        return None;
    }
    let start = ahead.len();
    Some(LiteralWord {
        line: u32::try_from(ahead.matches('\n').count()).ok()?,
        start,
        inner: start + 1..start + 1 + value.len(),
        folds: None,
    })
}

fn inner_range(source_map: &SourceMap<'_>, tokens: &[Token]) -> std::ops::Range<usize> {
    let [token] = tokens else {
        return 0..0;
    };
    let start = token.span.start() as usize + usize::from(token.content_offset);
    start..start + source_map.token_text(*token).len()
}

fn literal_word<'src>(
    config: LexerConfig,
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
        let start = list_start + u32::try_from(element.value.start).ok()?;
        words.push(ArgvWord::Literal {
            start,
            inner: start as usize..start as usize + element.value.len(),
            text: Cow::Borrowed(&list[element.value]),
        });
        next = element.next;
    }
    Some(words)
}

/// What each word of `command` contributes to its arguments.
fn group_literals(command: &str, config: LexerConfig) -> Option<Vec<ArgvWord<'_>>> {
    let tokens = Lexer::with_config(command, config).tokenise_all().ok()?;
    let grouped = group_commands(&tokens, command, config);
    let [entry] = grouped.as_slice() else {
        return None;
    };
    let source_map = SourceMap::new(command);
    let words = entry
        .words
        .iter()
        .flat_map(|word| {
            let tokens = &tokens[word.tokens.clone()];
            if word.expand {
                return expanded_words(&source_map, tokens)
                    .unwrap_or_else(|| vec![ArgvWord::Unknown]);
            }
            vec![
                literal_word(config, &source_map, tokens).map_or(ArgvWord::Substituted, |text| {
                    ArgvWord::Literal {
                        text,
                        start: word.span.start(),
                        inner: inner_range(&source_map, tokens),
                    }
                }),
            ]
        })
        .collect();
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
        eval_runs_directly: bool,
    ) -> Self {
        Self {
            asm,
            pc: Cell::new(0),
            substitution_paths: RefCell::new(Vec::new()),
            caller: RefCell::new(Weak::new()),
            context,
            part_of_procedure,
            eval_runs_directly,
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
    /// compiles apart from the script holding it (`if`, a loop, an `eval` that
    /// does not run directly).
    pub(crate) fn in_compiled_body(&self) -> bool {
        let in_region = |frame: &Self| {
            separate_evaluations(&frame.asm, frame.instruction(), false)
                .iter()
                .any(|region| !(frame.eval_runs_directly && is_eval_region(region)))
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

    /// Whether the current command is one of the script of an `eval` that runs
    /// directly.
    pub(crate) fn in_direct_eval(&self) -> bool {
        self.eval_runs_directly
            && self
                .separate_evaluations()
                .first()
                .is_some_and(|region| is_eval_region(region))
    }

    /// Whether the current command is evaluated straight from a file. Only such
    /// a command publishes the locations of its literal words.
    pub(crate) fn evaluates_words_directly(&self) -> bool {
        self.context.direct_source && !self.in_compiled_body()
    }

    /// The operand line of the instruction being executed
    /// ([`Instruction::expression_line`]).
    pub(crate) fn expression_line(&self) -> Option<u32> {
        self.instruction()
            .map(|instruction| instruction.expression_line)
            .filter(|line| *line != 0)
    }

    /// The current command and the line of it its instructions count.
    fn command(&self) -> (&str, u32) {
        self.instruction()
            .map_or(("", 1), Instruction::error_info_text)
    }

    /// Where the current command is written.
    fn command_place(&self) -> CommandPlace {
        let (command, line) = self.command();
        let from = self.command_start();
        self.place(command, line, from, &self.separate_evaluations())
    }

    /// From where on to look for the current command in its script: its own
    /// start or else its statement's, if its instructions tell.
    fn command_start(&self) -> usize {
        self.instruction()
            .filter(|_| self.asm.body_base_line == 0)
            .and_then(|instruction| {
                let command = instruction.error_info_command.as_ref();
                let offset = command.map_or(0, |command| command.offset);
                Some((instruction.source_span?.start() + offset) as usize)
            })
            .unwrap_or(0)
    }

    /// Where `command`, on `line` of the instructions, at `from` or later and
    /// within the inlined bodies `around` it, is written.
    fn place(
        &self,
        command: &str,
        line: u32,
        from: usize,
        around: &[&ErrorRegion],
    ) -> CommandPlace {
        let origin = &self.context.origin;
        let line = self.body_line(line);
        let at = origin
            .folds
            .as_ref()
            .map(|folds| folds.locate(line, command, from));
        let folded = |at: Option<usize>| {
            at.zip(origin.folds.as_ref())
                .map_or(0, |(at, folds)| folds.before(at))
        };
        let apart = around
            .iter()
            .find(|region| self.eval_runs_directly && is_eval_region(region))
            .filter(|_| self.effective_file().is_none());
        if apart.is_some()
            && let Some(arm) = list_arm_in_direct_eval(around)
        {
            return CommandPlace {
                line: line.saturating_sub(self.body_line(arm.line_base)),
                at,
                in_procedure: false,
            };
        }
        let Some(region) = apart else {
            return CommandPlace {
                line: origin
                    .line_base
                    .saturating_add(line)
                    .saturating_add(folded(at)),
                at,
                in_procedure: origin.in_procedure,
            };
        };
        // The body is the command's only word in braces.
        let before = region.cmd_text.find(['{', '"']).unwrap_or(0);
        let command_line = self.body_line(region.cmd_line);
        let body = (origin.folds.as_ref())
            .map(|folds| folds.locate(command_line, &region.cmd_text, 0) + before);
        let lines = region.cmd_text[..before].matches('\n').count();
        let body_line = command_line.saturating_add(u32::try_from(lines).unwrap_or(0));
        CommandPlace {
            line: (line + folded(at))
                .saturating_sub(body_line + folded(body))
                .saturating_add(1),
            at,
            in_procedure: false,
        }
    }

    /// Where `script`, run as part of the current command, starts: on `line`
    /// of the body.
    pub(crate) fn nested_place(&self, line: u32, script: &str) -> FrameOrigin {
        let line = match self.asm.body_base_line {
            0 => line,
            base => line.saturating_add(base).saturating_sub(1),
        };
        let place = self.place(
            script,
            line,
            self.command_start(),
            &self.separate_evaluations(),
        );
        FrameOrigin {
            file: self.context.origin.file.clone(),
            line_base: place.line.saturating_sub(1),
            in_procedure: place.in_procedure,
            folds: self.folds_at(place.at, script.len()),
        }
    }

    fn folds_at(&self, at: Option<usize>, length: usize) -> Option<FoldedScript> {
        let at = at?;
        self.context.origin.folds.as_ref()?.within(at..at + length)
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
    pub(crate) fn last_literal_line(&self, config: LexerConfig, argc: usize) -> Option<u32> {
        (1..argc)
            .try_fold(0, |_, index| self.literal_word_line(config, index, argc))
            .map(|line| self.body_line(line))
    }

    pub(crate) fn literal_argument_at_index(
        &self,
        config: LexerConfig,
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
        config: LexerConfig,
        from_end: usize,
        value: &Value,
    ) -> Option<FrameOrigin> {
        self.literal_word_location(config, CommandWord::FromEnd(from_end), Some(value))
    }

    /// Where the current command starts.
    pub(crate) fn command_origin(&self) -> Option<FrameOrigin> {
        let file = self.effective_file()?;
        Some(FrameOrigin {
            line_base: self.command_place().line.saturating_sub(1),
            file: Some(file),
            ..FrameOrigin::default()
        })
    }

    fn literal_word_location(
        &self,
        config: LexerConfig,
        position: CommandWord,
        value: Option<&Value>,
    ) -> Option<FrameOrigin> {
        let word = self.literal_word_in_command(config, position, value)?;
        let place = self.command_place();
        // The command's own folded lines are between its start and the word.
        let folds = place.at.zip(self.context.origin.folds.as_ref());
        let folded = folds.map_or(0, |(at, folds)| {
            folds.before(at + word.start) - folds.before(at)
        });
        Some(FrameOrigin {
            line_base: place
                .line
                .saturating_add(word.line)
                .saturating_add(folded)
                .saturating_sub(1),
            file: self.effective_file(),
            in_procedure: place.in_procedure,
            folds: word
                .folds
                .or_else(|| self.folds_at(Some(place.at? + word.inner.start), word.inner.len())),
        })
    }

    /// The origin of `script`, which counts its own lines, if it is a literal
    /// word of the current command that folded some.
    pub(crate) fn folded_word(&self, config: LexerConfig, script: &str) -> Option<FrameOrigin> {
        let (command, _) = self.command();
        if self.context.origin.folds.is_none() && !command.contains("\\\n") {
            return None;
        }
        let words = group_literals(command, config)?;
        let (from_end, _) = (words.iter().rev().enumerate())
            .find(|(_, word)| matches!(word, ArgvWord::Literal { text, .. } if *text == script))?;
        let origin = self.literal_word_location(config, CommandWord::FromEnd(from_end), None)?;
        origin.folds.is_some().then(|| origin.relative())
    }

    /// Whether the current command belongs to a procedure's body and counts its
    /// lines.
    pub(crate) fn in_procedure_body(&self) -> bool {
        self.command_place().in_procedure
    }

    /// Whether the last word of the current command folds lines itself, which
    /// keeps the release from compiling the command.
    pub(crate) fn last_word_folds(&self, config: LexerConfig) -> bool {
        self.literal_word_in_command(config, CommandWord::FromEnd(0), None)
            .is_some_and(|word| word.folds.is_some())
    }

    /// Where the `range` of the last word of the current command is, `line`
    /// lines below its start.
    pub(crate) fn place_in_last_word(
        &self,
        config: LexerConfig,
        line: u32,
        range: std::ops::Range<usize>,
    ) -> Option<FrameOrigin> {
        let mut origin = self.literal_word_location(config, CommandWord::FromEnd(0), None)?;
        origin.line_base = origin.line_base.saturating_add(line);
        if let Some(folds) = origin.folds.take() {
            origin.line_base = origin.line_base.saturating_add(folds.before(range.start));
            origin.folds = folds.within(range);
        }
        Some(origin)
    }

    /// The line the word at `index` of the `argc` words of the current command
    /// starts on, as its instructions count lines: the command's own line
    /// where the word is no literal.
    pub(crate) fn argument_line(&self, config: LexerConfig, index: usize, argc: usize) -> u32 {
        self.literal_word_line(config, index, argc)
            .unwrap_or_else(|| self.command_line())
    }

    /// [`Self::argument_line`] for a word that is a literal.
    pub(crate) fn literal_word_line(
        &self,
        config: LexerConfig,
        index: usize,
        argc: usize,
    ) -> Option<u32> {
        let word = CommandWord::Index { index, argc };
        let word = self.literal_word_in_command(config, word, None)?;
        Some(self.command_line().saturating_add(word.line))
    }

    fn command_line(&self) -> u32 {
        self.instruction()
            .map_or(1, |instruction| instruction.error_info_text().1.max(1))
    }

    /// Where a literal word of the current command is in it.
    fn literal_word_in_command(
        &self,
        config: LexerConfig,
        position: CommandWord,
        value: Option<&Value>,
    ) -> Option<LiteralWord> {
        let (command, _) = self.command();
        // Only an escape makes a literal word differ from its text.
        if let Some(value) = value.filter(|_| !command.contains('\\')) {
            let value = value.to_str();
            if !command.contains(value.as_ref()) {
                return None;
            }
            if matches!(position, CommandWord::FromEnd(0))
                && let Some(word) = last_braced_word(command, &value)
            {
                return Some(word);
            }
        }
        let words = group_literals(command, config)?;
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
        let ArgvWord::Literal { text, start, inner } = &words[index] else {
            return None;
        };
        if value.is_some_and(|value| text.as_ref() != value.to_str().as_ref()) {
            return None;
        }
        let raw = command.get(inner.clone())?;
        Some(LiteralWord {
            line: SourceMap::new(command).position_at(*start).line,
            start: *start as usize,
            inner: inner.clone(),
            folds: FoldedScript::of_braced_word(WordValueRules::from_config(&config), raw),
        })
    }

    /// The frame's dictionary. `evaluation` selects the command around one of
    /// [`Self::separate_evaluations`] instead of the current command.
    fn value(&self, vm: &Vm, evaluation: Option<usize>) -> Value {
        let evaluations = self.separate_evaluations();
        let (command, place) = match evaluation.and_then(|index| evaluations.get(index..)) {
            Some([region, around @ ..]) => {
                let command = region.cmd_text.as_str();
                (command, self.place(command, region.cmd_line, 0, around))
            }
            _ => (self.command().0, self.command_place()),
        };
        let line = place.line;
        let file = self.effective_file();
        let kind = match (file.as_ref(), place.in_procedure) {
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
