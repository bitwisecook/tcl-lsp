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

//! Script text the passes over one module have already read.
//!
//! The binding walk, the caller-frame summaries and the CFG builder each read
//! the same command substitutions and procedure bodies. [`ReadScripts`] keeps
//! what depends on the text and the registry alone, so one compilation splits
//! and lowers each text once. A clone shares the tables.

use std::cell::{OnceCell, RefCell};
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use tcl_lexer::{LexerConfig, SourceMap, TokenType};
use tcl_registry::CommandRegistry;

use crate::ir::Module;
use crate::ir_helpers::{
    CommandReach, CommandSurface, CommandWord, EmbeddedCommandObserver, EmbeddedHeadResolver,
    EvaluatedCommandSubstitutionSurfaces, EvaluatedCommandSubstitutions, ResolvedEmbeddedHead,
    SurfaceSource, tokenise_command_words_afresh,
};

/// The commands of a text, each as its words.
pub(crate) type SplitCommands = Rc<[Rc<Vec<CommandWord>>]>;

/// The part of a word that Tcl substitutes, in the order it does.
#[derive(Clone)]
pub(crate) struct Substitution {
    pub(crate) kind: SubstitutionKind,
    /// Where the word holds its text, without what encloses it.
    pub(crate) text: Range<usize>,
}

#[derive(Clone, Copy)]
pub(crate) enum SubstitutionKind {
    /// The index of a `$name(index)`.
    Index,
    /// The expression of a `$[…]` that stands for `[expr …]`.
    Expression,
    /// The script of a `[…]`.
    Command,
}

/// What a lexer configuration alone makes of one text. Nothing here may depend
/// on the commands a registry has: the table outlives the module.
#[derive(Default)]
struct Reading {
    commands: OnceCell<SplitCommands>,
    /// `None` for a text that does not lex.
    substitutions: OnceCell<Option<Rc<[Substitution]>>>,
}

type Readings = FxHashMap<LexerConfig, FxHashMap<Rc<str>, Rc<Reading>>>;

/// The readings of the last texts asked for. The older half goes when the
/// newer is full, so a text that is still asked for stays.
#[derive(Default)]
struct Kept {
    newer: Readings,
    older: Readings,
    /// About how many bytes `newer` holds.
    bytes: usize,
}

impl Kept {
    /// About how many bytes one half may hold.
    const HALF: usize = 4 << 20;

    fn reading(&mut self, text: &str, config: LexerConfig) -> Rc<Reading> {
        if let Some(reading) = self.newer.get(&config).and_then(|known| known.get(text)) {
            return Rc::clone(reading);
        }
        let known = self.older.get_mut(&config);
        let (text, reading) = known
            .and_then(|known| known.remove_entry(text))
            .unwrap_or_else(|| (Rc::from(text), Rc::default()));
        let size = text.len() + reading.bytes();
        self.grow(size);
        self.newer
            .entry(config)
            .or_default()
            .insert(text, Rc::clone(&reading));
        reading
    }

    fn grow(&mut self, by: usize) {
        if self.bytes + by > Self::HALF {
            self.older = std::mem::take(&mut self.newer);
            self.bytes = 0;
        }
        self.bytes += by;
    }
}

/// About how many bytes `commands` hold.
fn commands_bytes(commands: &SplitCommands) -> usize {
    let words = commands.iter().flat_map(|words| words.iter());
    let bytes = |word: &CommandWord| size_of::<CommandWord>() + word.text.len() + word.raw.len();
    words.map(bytes).sum()
}

impl Reading {
    /// About how many bytes this holds.
    fn bytes(&self) -> usize {
        let substitutions = self.substitutions.get().and_then(Option::as_deref);
        size_of::<Self>()
            + self.commands.get().map_or(0, commands_bytes)
            + substitutions.map_or(0, size_of_val)
    }
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

fn reading_of(text: &str, config: LexerConfig) -> Rc<Reading> {
    KEPT.with_borrow_mut(|kept| kept.reading(text, config))
}

/// The commands of `text`, split as
/// [`tokenise_command_words`](crate::ir_helpers::tokenise_command_words) says.
pub(crate) fn text_commands(text: &str, config: LexerConfig) -> SplitCommands {
    let reading = reading_of(text, config);
    let commands = reading.commands.get_or_init(|| {
        let commands: SplitCommands = tokenise_command_words_afresh(text, config).into();
        KEPT.with_borrow_mut(|kept| kept.grow(commands_bytes(&commands)));
        commands
    });
    Rc::clone(commands)
}

/// The substitutions of `text`, read as a quoted word; `None` where it does not
/// lex.
pub(crate) fn text_substitutions(text: &str, config: LexerConfig) -> Option<Rc<[Substitution]>> {
    let reading = reading_of(text, config);
    let substitutions = reading.substitutions.get_or_init(|| {
        let substitutions = lex_substitutions(text, config);
        let bytes = substitutions.as_deref().map_or(0, size_of_val);
        KEPT.with_borrow_mut(|kept| kept.grow(bytes));
        substitutions
    });
    substitutions.clone()
}

fn lex_substitutions(text: &str, config: LexerConfig) -> Option<Rc<[Substitution]>> {
    let lexer = crate::word_subst::substituted_text_lexer(text, config);
    let tokens = lexer.tokenise_all().ok()?;
    let source_map = SourceMap::new(text);
    let mut found = Vec::new();
    for token in tokens {
        let kind = match token.kind {
            TokenType::Var => {
                let index = crate::word_subst::var_index(text, token, config);
                found.extend(index.map(|text| Substitution {
                    kind: SubstitutionKind::Index,
                    text,
                }));
                continue;
            }
            TokenType::ExprSugar => SubstitutionKind::Expression,
            TokenType::Cmd => SubstitutionKind::Command,
            _ => continue,
        };
        let inner = source_map.token_text(token);
        let start = inner.as_ptr() as usize - text.as_ptr() as usize;
        found.push(Substitution {
            kind,
            text: start..start + inner.len(),
        });
    }
    Some(found.into())
}

/// The commands that the substitutions of a few words run, kept for each
/// registry by its generation, which no two registries share.
#[derive(Default)]
struct Walks {
    newer: Kepts,
    older: Kepts,
    bytes: usize,
}

/// A walk by its registry and the hash of its start. Of two with one hash, the
/// later stays.
type Kepts = FxHashMap<(u64, u64), Rc<Walk>>;

struct Walk {
    start: OwnedStart,
    /// What the walk asked of its caller, and told it, in order.
    asked: Vec<Asked>,
    found: Rc<EvaluatedCommandSubstitutions>,
}

enum Asked {
    /// The command a head reaches.
    Head(Box<str>, Option<ResolvedEmbeddedHead>),
    /// A command of the walk was complete.
    Command(Rc<Vec<CommandWord>>, CommandReach),
}

/// What a walk asks of its caller, and tells it.
#[derive(Clone, Copy)]
pub(crate) struct Outside<'a> {
    pub(crate) heads: Option<EmbeddedHeadResolver<'a>>,
    pub(crate) observe: Option<EmbeddedCommandObserver<'a>>,
}

impl Outside<'_> {
    /// Tell the caller of each command in `asked`. `Err` with the steps that
    /// went the same, once a head reaches another command than it did.
    fn replay(self, asked: &[Asked]) -> Result<(), &[Asked]> {
        for (at, step) in asked.iter().enumerate() {
            match step {
                Asked::Head(head, reached) => {
                    if self.heads.is_some_and(|heads| heads(head) != *reached) {
                        return Err(&asked[..at]);
                    }
                }
                Asked::Command(words, reach) => {
                    if let Some(observe) = self.observe {
                        observe(words, *reach);
                    }
                }
            }
        }
        Ok(())
    }
}

struct OwnedStart {
    words: Vec<(OwnedSource, bool)>,
    flags: [bool; 6],
}

enum OwnedSource {
    Word(Box<str>),
    MathCall(Box<str>, usize),
}

impl OwnedStart {
    fn of(surfaces: &EvaluatedCommandSubstitutionSurfaces<'_>, trusts: bool, kind: (bool, bool)) -> Self {
        let owned = |surface: &CommandSurface<'_>| {
            let source = match surface.source {
                SurfaceSource::Word(text) => OwnedSource::Word(text.into()),
                SurfaceSource::MathCall { function, arity } => {
                    OwnedSource::MathCall(function.into(), arity)
                }
            };
            (source, surface.may_skip)
        };
        Self {
            words: surfaces.surfaces.iter().map(owned).collect(),
            flags: [surfaces.opaque, surfaces.conditional, surfaces.target, trusts, kind.0, kind.1],
        }
    }

    fn is(&self, surfaces: &EvaluatedCommandSubstitutionSurfaces<'_>, trusts: bool, kind: (bool, bool)) -> bool {
        self.flags == [surfaces.opaque, surfaces.conditional, surfaces.target, trusts, kind.0, kind.1]
            && self.words.len() == surfaces.surfaces.len()
            && self.words.iter().zip(&surfaces.surfaces).all(|((source, may_skip), surface)| {
                *may_skip == surface.may_skip
                    && match (source, surface.source) {
                        (OwnedSource::Word(own), SurfaceSource::Word(text)) => **own == *text,
                        (OwnedSource::MathCall(own, of), SurfaceSource::MathCall { function, arity }) => {
                            **own == *function && *of == arity
                        }
                        _ => false,
                    }
            })
    }
}

thread_local! {
    static WALKS: RefCell<Walks> = RefCell::default();
}

/// What `walk` finds from `surfaces`, which is run only where no earlier walk
/// of them asked `outside` the same and had the same answers.
pub(crate) fn walk_once(
    surfaces: &EvaluatedCommandSubstitutionSurfaces<'_>,
    (registry, trusts): (&CommandRegistry, bool),
    outside: Outside<'_>,
    walk: impl FnOnce(Outside<'_>) -> EvaluatedCommandSubstitutions,
) -> Rc<EvaluatedCommandSubstitutions> {
    let kind = (outside.heads.is_some(), outside.observe.is_some());
    let mut hasher = rustc_hash::FxHasher::default();
    (surfaces, trusts, kind).hash(&mut hasher);
    let key = (registry.generation(), hasher.finish());
    let known = WALKS.with_borrow(|walks| {
        let find = |kept: &Kepts| {
            let walk = kept.get(&key)?;
            walk.start.is(surfaces, trusts, kind).then(|| Rc::clone(walk))
        };
        find(&walks.newer).or_else(|| find(&walks.older))
    });
    // The steps of an earlier walk that this one has taken already.
    let mut taken: &[Asked] = &[];
    if let Some(walk) = &known {
        match outside.replay(&walk.asked) {
            Ok(()) => return Rc::clone(&walk.found),
            Err(same) => taken = same,
        }
    }
    let asked = RefCell::new(Vec::new());
    let found = {
        let heads = |head: &str| {
            let step = taken.get(asked.borrow().len());
            let reached = if let Some(Asked::Head(_, reached)) = step {
                reached.clone()
            } else {
                outside.heads.and_then(|heads| heads(head))
            };
            asked.borrow_mut().push(Asked::Head(head.into(), reached.clone()));
            reached
        };
        let observe = |words: &Rc<Vec<CommandWord>>, reach: CommandReach| {
            if asked.borrow().len() >= taken.len()
                && let Some(observe) = outside.observe
            {
                observe(words, reach);
            }
            asked.borrow_mut().push(Asked::Command(Rc::clone(words), reach));
        };
        Rc::new(walk(Outside {
            heads: outside.heads.map(|_| &heads as EmbeddedHeadResolver<'_>),
            observe: outside.observe.map(|_| &observe as EmbeddedCommandObserver<'_>),
        }))
    };
    let asked = asked.into_inner();
    let text: usize = surfaces.words().map(str::len).sum();
    let size = text + found.bytes() + asked.len() * size_of::<Asked>();
    let walk = Walk {
        start: OwnedStart::of(surfaces, trusts, kind),
        asked,
        found: Rc::clone(&found),
    };
    WALKS.with_borrow_mut(|walks| {
        if walks.bytes + size > Kept::HALF {
            walks.older = std::mem::take(&mut walks.newer);
            walks.bytes = 0;
        }
        walks.bytes += size;
        walks.newer.insert(key, Rc::new(walk));
    });
    found
}

/// The modules lowered for one procedure name, by body.
type LoweredBodies = Vec<(String, Rc<Module>)>;

#[derive(Default)]
struct Tables {
    commands: RefCell<FxHashMap<String, SplitCommands>>,
    procedures: RefCell<FxHashMap<String, LoweredBodies>>,
}

/// The tables of one module and one registry. Never share them between
/// registries: neither key names the dialect.
#[derive(Clone, Default)]
pub(crate) struct ReadScripts(Rc<Tables>);

impl ReadScripts {
    /// [`text_commands`] of `source`.
    pub(crate) fn commands(&self, source: &str, config: LexerConfig) -> SplitCommands {
        if let Some(commands) = self.0.commands.borrow().get(source) {
            return Rc::clone(commands);
        }
        let commands = text_commands(source, config);
        self.0
            .commands
            .borrow_mut()
            .insert(source.to_owned(), Rc::clone(&commands));
        commands
    }

    /// The module `lower` makes of `body`, the body of procedure `qname`.
    pub(crate) fn procedure(
        &self,
        qname: &str,
        body: &str,
        registry: &CommandRegistry,
        lower: impl FnOnce(&str, &str, &CommandRegistry) -> Module,
    ) -> Rc<Module> {
        if let Some(bodies) = self.0.procedures.borrow().get(qname)
            && let Some((_, module)) = bodies.iter().find(|(source, _)| source == body)
        {
            return Rc::clone(module);
        }
        let module = Rc::new(lower(body, qname, registry));
        self.0
            .procedures
            .borrow_mut()
            .entry(qname.to_owned())
            .or_default()
            .push((body.to_owned(), Rc::clone(&module)));
        module
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_text_is_split_once() {
        let read = ReadScripts::default();
        let split = |source: &str| read.commands(source, LexerConfig::default());
        let first = split("set a [b]; c {d e}");
        assert_eq!(first.len(), 2);
        assert!(Rc::ptr_eq(&first, &split("set a [b]; c {d e}")));
        assert!(!Rc::ptr_eq(&first, &split("set a [b]")));
    }

    #[test]
    fn a_body_is_lowered_once_for_each_procedure_name() {
        let registry = CommandRegistry::build_default();
        let read = ReadScripts::default();
        let mut lowered = 0;
        let mut procedure = |qname: &str, body: &str| {
            read.procedure(qname, body, &registry, |body, _, registry| {
                lowered += 1;
                crate::lowering::lower_to_ir(body, registry)
            })
        };
        let first = procedure("::a::p", "set x 1");
        assert!(Rc::ptr_eq(&first, &procedure("::a::p", "set x 1")));
        procedure("::b::p", "set x 1");
        procedure("::a::p", "set x 2");
        assert_eq!(lowered, 3);
    }
}
