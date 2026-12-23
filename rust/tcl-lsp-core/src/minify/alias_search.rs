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

//! Short variables for text a script repeats: `set a {…}` once, `$a` per use.
//!
//! Text comes from three places, sharing one pool: command words, the literal
//! runs of quoted words, and whole braced words. Repeats are found with a
//! suffix array (the Lempel–Ziv step). Which of them get a variable is a
//! search over exact output sizes: every word is spelled by the cheapest mix
//! of literal bytes and references, and phrases are added and dropped while
//! that shrinks the total. A phrase may itself be spelled with shorter ones,
//! as in grammar compression. The most used phrases then get the shortest
//! names (the Huffman step).

use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet};
use std::fmt::Write as _;

use tcl_dialect::TclVersion;
use tcl_dialect::model::Family;
use tcl_lexer::{SourceMap, TokenType};
use tcl_registry::CommandRegistry;

use super::{
    Arg, Edit, MinifyEnv, Reach, ScriptPlace, SymbolMap, WordRoles, apply_edits, braces_nested,
    can_strip_quotes, core_family, extends_dollar_ref, for_each_command, inner_range,
    is_clause_keyword,
};

/// Shorter text than this never pays for a reference.
const MIN_PHRASE: usize = 3;
/// Phrases the search considers, best first.
const MAX_CANDIDATES: usize = 400;
/// Rounds of adding and dropping phrases after the first selection.
const MAX_ROUNDS: usize = 4;
/// What a definition adds to its name and text: `set `, a space and a `;`
/// alone, or two spaces when several share a command.
const DEFINITION_OVERHEADS: [usize; 2] = [6, 2];

/// Where a word's text sits, for the symbol map.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Head,
    Argument,
    Quoted,
}

/// A stretch of text references may replace.
struct Segment {
    text: String,
    /// The bytes an edit of the whole segment replaces: wider than the text
    /// when that drops the word's delimiters.
    outer: std::ops::Range<usize>,
    /// Offset of the text in the source.
    start: usize,
    /// Only the whole text can be replaced.
    whole_only: bool,
    /// What a reference here starts with: `::` where `$a` would be local.
    namespace: &'static str,
    /// Whether the byte after the text would extend a reference before it.
    extends: bool,
    place: Place,
}

/// One use of a phrase in a segment's text.
#[derive(Clone, Copy)]
struct Use {
    start: usize,
    phrase: usize,
}

struct Phrase {
    text: String,
    /// The segments that hold the phrase.
    segments: Vec<usize>,
}

/// Alias the text `source` repeats, when that makes it shorter.
pub(super) fn alias_repeats(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
    mut claimed: HashSet<String>,
    symbol_map: &mut SymbolMap,
) -> String {
    let segments = segments(source, dialect, registry);
    let candidates = candidates(&segments);
    if candidates.is_empty() {
        return source.to_owned();
    }
    let names: Vec<String> = alias_names()
        .filter(|name| claimed.insert(name.clone()))
        .take(candidates.len())
        .collect();
    let mut search = Search::new(segments, candidates, &names);
    let preamble = Preamble::of(dialect);
    let (text, map) = DEFINITION_OVERHEADS
        .iter()
        .map(|&overhead| {
            search.run(overhead);
            let mut map = symbol_map.clone();
            (search.write(source, &names, preamble, &mut map), map)
        })
        .min_by_key(|(text, _)| text.len())
        .expect("two attempts");
    if text.len() >= source.len() {
        return source.to_owned();
    }
    *symbol_map = map;
    without_spare_quotes(&text, dialect, registry)
}

/// `source` without the quotes its aliases made unnecessary.
fn without_spare_quotes(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> String {
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    let env = MinifyEnv::new(dialect, registry, &identities);
    let mut edits: Vec<Edit> = Vec::new();
    for_each_command(
        source,
        env,
        Reach::SameInterpreter,
        &mut |_, command, place| {
            for arg in command.iter().filter(|arg| arg.is_quoted) {
                let start = (place.base + arg.tokens[0].span.start()) as usize;
                let word = source[start..].strip_prefix('"').and_then(|rest| {
                    let text = &rest[..rest.find('"')?];
                    // `\"` is not the closing quote, and an unquoted literal `]`
                    // would end a substitution.
                    (!text.contains(['\\', ']'])
                        && can_strip_quotes(text, dialect.grammar.braced_var))
                    .then_some(text)
                });
                if let Some(text) = word {
                    edits.push((start, text.len() + 2, text.to_owned()));
                }
            }
        },
    );
    apply_edits(source, edits)
}

/// Every name an alias can have, shortest first.
fn alias_names() -> impl Iterator<Item = String> {
    const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789";
    let single = FIRST.iter().map(|&a| char::from(a).to_string());
    let double = FIRST.iter().flat_map(|&a| {
        FIRST
            .iter()
            .map(move |&b| format!("{}{}", char::from(a), char::from(b)))
    });
    single.chain(double)
}

/// Gathers the text of a script that references may replace.
struct Collector<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    segments: Vec<Segment>,
    /// Whole braced words.
    braced: Vec<Segment>,
}

/// The text of `source` that references may replace.
fn segments(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<Segment> {
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    let env = MinifyEnv::new(dialect, registry, &identities);
    let mut collector = Collector {
        source,
        dialect,
        segments: Vec::new(),
        braced: Vec::new(),
    };
    for_each_command(
        source,
        env,
        Reach::SameInterpreter,
        &mut |sm: &SourceMap, command: &[Arg], place| {
            let names = WordRoles::of(sm, command, env).variable_names;
            for (i, arg) in command.iter().enumerate() {
                // A variable name stays literal: a procedure links the local
                // its compiler saw spelled.
                if !names.contains(&i) {
                    let kind = if i == 0 { Place::Head } else { Place::Argument };
                    collector.word(sm, arg, place, kind);
                }
            }
        },
    );
    collector.finish()
}

impl Collector<'_> {
    fn word(&mut self, sm: &SourceMap, arg: &Arg, script: ScriptPlace, place: Place) {
        // Reading a condition or body from a variable is checked on Tcl alone.
        let core = core_family(self.dialect) == Some(Family::Tcl);
        let namespace = if script.global_frame { "" } else { "::" };
        let single = arg.tokens.len() == 1;
        for &tok in &arg.tokens {
            let start = script.base as usize + inner_range(sm, tok).start;
            let text = sm.token_text(tok);
            let end = start + text.len();
            match tok.kind {
                TokenType::Str if single && core => {
                    if let Some(mut word) = self.segment(start, text, place, namespace) {
                        word.outer = start - 1..end + 1;
                        word.whole_only = true;
                        self.braced.push(word);
                    }
                }
                TokenType::Esc if arg.is_quoted => {
                    let bytes = self.source.as_bytes();
                    let quoted = single
                        && start > 0
                        && bytes[start - 1] == b'"'
                        && bytes.get(end) == Some(&b'"');
                    let escapes = self.dialect.grammar.escapes;
                    for run in tcl_lexer::split_backslash_escapes_in(text, escapes) {
                        let part = &text[run.start..run.end];
                        if run.is_escape {
                            continue;
                        }
                        if let Some(mut segment) =
                            self.segment(start + run.start, part, Place::Quoted, namespace)
                        {
                            if quoted && part.len() == text.len() {
                                segment.outer = start - 1..end + 1;
                            }
                            self.segments.push(segment);
                        }
                    }
                }
                TokenType::Esc if !is_clause_keyword(text) && is_bare(text) => {
                    let segment = self.segment(start, text, place, namespace);
                    self.segments.extend(segment);
                }
                _ => {}
            }
        }
    }

    /// `None` for text too short to alias, or decoded rather than written so.
    fn segment(
        &self,
        start: usize,
        text: &str,
        place: Place,
        namespace: &'static str,
    ) -> Option<Segment> {
        let end = start + text.len();
        (text.len() >= MIN_PHRASE && self.source.get(start..end) == Some(text)).then(|| Segment {
            text: text.to_owned(),
            outer: start..end,
            start,
            whole_only: false,
            namespace,
            extends: extends_dollar_ref(
                &self.source.as_bytes()[end..],
                self.dialect.grammar.var_syntax,
            ),
            place,
        })
    }

    fn finish(mut self) -> Vec<Segment> {
        // A braced word that holds code is worth more taken apart.
        let starts: BTreeSet<usize> = self.segments.iter().map(|segment| segment.start).collect();
        self.braced
            .retain(|word| starts.range(word.outer.clone()).next().is_none());
        self.braced
            .sort_by_key(|word| (word.outer.start, std::cmp::Reverse(word.outer.end)));
        let mut covered = 0;
        for word in self.braced {
            if word.outer.start >= covered {
                covered = word.outer.end;
                self.segments.push(word);
            }
        }
        self.segments.sort_by_key(|segment| segment.start);
        self.segments
    }
}

/// The repeats worth trying, best first.
fn candidates(segments: &[Segment]) -> Vec<String> {
    let mut found: HashMap<String, usize> = HashMap::new();
    let mut whole: HashMap<&str, usize> = HashMap::new();
    for segment in segments {
        *whole.entry(&segment.text).or_default() += 1;
    }
    for (text, count) in whole {
        if count > 1 {
            found.insert(text.to_owned(), count);
        }
    }

    // `\0` ends a segment. A repeat may not cross one.
    let mut corpus: Vec<u8> = Vec::new();
    for segment in segments.iter().filter(|segment| !segment.whole_only) {
        corpus.extend(segment.text.bytes());
        corpus.push(0);
    }
    let suffixes = suffix_array(&corpus);
    let shared: Vec<usize> = suffixes
        .windows(2)
        .map(|pair| shared_prefix(&corpus[pair[0]..], &corpus[pair[1]..]))
        .collect();
    for (at, &len) in shared.iter().enumerate() {
        // Each run of suffixes sharing `len` bytes is counted once, from its
        // first pair.
        if len < MIN_PHRASE
            || at > 0 && shared[..at].iter().rev().find(|&&l| l <= len) == Some(&len)
        {
            continue;
        }
        let before = shared[..at].iter().rev().take_while(|&&l| l >= len).count();
        let after = shared[at..].iter().take_while(|&&l| l >= len).count();
        let uses = &suffixes[at - before..=at + after];
        // The same repeat with one more byte in front is better.
        let front = |&use_: &usize| use_.checked_sub(1).map(|i| corpus[i]);
        let first = front(&uses[0]);
        if first.is_some_and(|b| b != 0) && uses.iter().all(|use_| front(use_) == first) {
            continue;
        }
        if let Ok(text) = std::str::from_utf8(&corpus[uses[0]..uses[0] + len]) {
            let count = found.entry(text.to_owned()).or_default();
            *count = (*count).max(uses.len());
        }
    }

    let mut ranked: Vec<(usize, String)> = found
        .into_iter()
        .filter(|(text, _)| braces_nested(text))
        .filter_map(|(text, count)| {
            // At best a reference is `$a` and a definition adds four bytes.
            let saved = (count * (text.len() - 2)).checked_sub(text.len() + 4)?;
            (saved > 0).then_some((saved, text))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked.truncate(MAX_CANDIDATES);
    ranked.into_iter().map(|(_, text)| text).collect()
}

fn suffix_array(text: &[u8]) -> Vec<usize> {
    let mut suffixes: Vec<usize> = (0..text.len()).collect();
    suffixes.sort_unstable_by(|&a, &b| text[a..].cmp(&text[b..]));
    suffixes
}

/// Bytes `a` and `b` share before they differ or a segment ends.
fn shared_prefix(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .take_while(|(a, b)| a == b && **a != 0)
        .count()
}

struct Search {
    segments: Vec<Segment>,
    phrases: Vec<Phrase>,
    /// Uses of any phrase, by segment and then by where they start.
    uses: Vec<Vec<Use>>,
    active: Vec<bool>,
    /// The current size of each segment.
    sizes: Vec<usize>,
    /// Name length by how many phrases are active.
    name_lengths: Vec<usize>,
    /// The first segment that is a phrase's definition: `phrases[i]` is
    /// defined by segment `definitions + i`.
    definitions: usize,
    /// One of [`DEFINITION_OVERHEADS`].
    overhead: usize,
}

impl Search {
    fn new(mut segments: Vec<Segment>, candidates: Vec<String>, names: &[String]) -> Self {
        let definitions = segments.len();
        segments.extend(candidates.iter().map(|text| Segment {
            outer: 0..text.len(),
            start: 0,
            whole_only: !quotable(text),
            namespace: "",
            extends: false,
            place: Place::Quoted,
            text: text.clone(),
        }));
        let mut phrases: Vec<Phrase> = candidates
            .into_iter()
            .map(|text| Phrase {
                text,
                segments: Vec::new(),
            })
            .collect();
        let mut by_text: HashMap<&[u8], Vec<usize>> = HashMap::new();
        for (index, phrase) in phrases.iter().enumerate() {
            by_text
                .entry(&phrase.text.as_bytes()[..MIN_PHRASE])
                .or_default()
                .push(index);
        }
        let uses: Vec<Vec<Use>> = segments
            .iter()
            .enumerate()
            .map(|(index, segment)| {
                let bytes = segment.text.as_bytes();
                (0..bytes.len().saturating_sub(MIN_PHRASE - 1))
                    .filter_map(|start| {
                        by_text
                            .get(&bytes[start..start + MIN_PHRASE])
                            .map(|found| (start, found))
                    })
                    .flat_map(|(start, found)| {
                        found.iter().map(move |&phrase| Use { start, phrase })
                    })
                    .filter(|found| {
                        let text = phrases[found.phrase].text.as_bytes();
                        bytes[found.start..].starts_with(text)
                            && (!segment.whole_only || text.len() == bytes.len())
                            && definitions + found.phrase != index
                    })
                    .collect()
            })
            .collect();
        for (index, found) in uses.iter().enumerate() {
            for use_ in found {
                let list = &mut phrases[use_.phrase].segments;
                if list.last() != Some(&index) {
                    list.push(index);
                }
            }
        }
        Self {
            sizes: vec![0; segments.len()],
            active: vec![false; phrases.len()],
            name_lengths: std::iter::once(1)
                .chain(names.iter().map(String::len))
                .collect(),
            segments,
            phrases,
            uses,
            definitions,
            overhead: 0,
        }
    }

    /// Take phrases while they pay, then revisit each choice in the light of
    /// the others.
    fn run(&mut self, overhead: usize) {
        self.overhead = overhead;
        self.active.fill(false);
        self.sizes = (0..self.segments.len())
            .map(|index| self.size(index))
            .collect();
        let mut queue: BinaryHeap<(usize, std::cmp::Reverse<usize>)> = (0..self.phrases.len())
            .filter_map(|phrase| Some((self.gain(phrase)?, std::cmp::Reverse(phrase))))
            .collect();
        while let Some((_, std::cmp::Reverse(phrase))) = queue.pop() {
            let Some(gain) = self.gain(phrase) else {
                continue;
            };
            if queue.peek().is_some_and(|&(next, _)| next > gain) {
                queue.push((gain, std::cmp::Reverse(phrase)));
            } else {
                self.toggle(phrase);
            }
        }
        for _ in 0..MAX_ROUNDS {
            let mut changed = false;
            for phrase in 0..self.phrases.len() {
                if self.gain(phrase).is_some() {
                    self.toggle(phrase);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Bytes saved by switching `phrase` between used and not, if any.
    fn gain(&mut self, phrase: usize) -> Option<usize> {
        let own = self.definitions + phrase;
        let was_active = self.active[phrase];
        let mut before = 0;
        let mut after = 0;
        let own_size = self.sizes[own];
        if was_active {
            before += own_size;
        } else {
            after += own_size;
        }
        let affected = std::mem::take(&mut self.phrases[phrase].segments);
        self.active[phrase] = !was_active;
        for &index in &affected {
            if self.counts(index) {
                before += self.sizes[index];
                after += self.size(index);
            }
        }
        self.active[phrase] = was_active;
        self.phrases[phrase].segments = affected;
        before.checked_sub(after).filter(|&saved| saved > 0)
    }

    fn toggle(&mut self, phrase: usize) {
        self.active[phrase] = !self.active[phrase];
        for at in 0..self.phrases[phrase].segments.len() {
            let index = self.phrases[phrase].segments[at];
            self.sizes[index] = self.size(index);
        }
    }

    /// Whether segment `index` is written out: a definition is only when its
    /// phrase is in use.
    fn counts(&self, index: usize) -> bool {
        index
            .checked_sub(self.definitions)
            .is_none_or(|phrase| self.active[phrase])
    }

    fn name_length(&self, phrase: usize) -> usize {
        // Names go by use, which is only settled at the end. Until then the
        // better candidates are taken to have the shorter ones.
        self.name_lengths[(phrase + 1).min(self.name_lengths.len() - 1)]
    }

    fn size(&self, index: usize) -> usize {
        let spelled = self.spell(index, &|phrase| self.name_length(phrase));
        let Some(phrase) = index.checked_sub(self.definitions) else {
            return spelled.size;
        };
        let plain = braced(&self.segments[index].text).len();
        let value = if spelled.uses.is_empty() {
            plain
        } else {
            // `"` twice.
            plain.min(spelled.size + 2)
        };
        self.overhead + self.name_length(phrase) + value
    }

    /// The shortest mix of literal bytes and active phrases for a segment.
    fn spell(&self, index: usize, name_length: &dyn Fn(usize) -> usize) -> Spelled {
        let segment = &self.segments[index];
        let len = segment.text.len();
        let delimiters = segment.outer.len() - len;
        let mut uses = self.uses[index]
            .iter()
            .rev()
            .filter(|found| self.active[found.phrase])
            .peekable();
        if uses.peek().is_none() {
            return Spelled {
                size: len + delimiters,
                uses: Vec::new(),
                drops_delimiters: false,
            };
        }
        let bytes = segment.text.as_bytes();
        // The best size of the text from each offset on, for a rest that starts
        // with a literal byte and for one that starts with a reference.
        let mut literal = vec![usize::MAX / 2; len + 1];
        let mut reference: Vec<(usize, Option<Use>)> = vec![(usize::MAX / 2, None); len + 1];
        literal[len] = 0;
        for at in (0..len).rev() {
            literal[at] = 1 + literal[at + 1].min(reference[at + 1].0);
            while let Some(&&found) = uses.peek() {
                if found.start != at {
                    break;
                }
                uses.next();
                let end = at + self.phrases[found.phrase].text.len();
                let plain = 1 + segment.namespace.len() + name_length(found.phrase);
                let braces = if extends_at(segment, bytes, end) {
                    2
                } else {
                    0
                };
                let whole = at == 0 && end == len;
                let size = if whole && delimiters > 0 {
                    // Outside its delimiters nothing follows the word.
                    plain.saturating_sub(delimiters)
                } else {
                    plain + (braces + literal[end]).min(reference[end].0)
                };
                if size < reference[at].0 && (!segment.whole_only || whole) {
                    reference[at] = (size, Some(found));
                }
            }
        }
        let mut chosen = Vec::new();
        let mut at = 0;
        let mut follows = reference[0].0 < literal[0];
        while at < len {
            if follows {
                let found = reference[at].1.expect("a reference starts here");
                let end = at + self.phrases[found.phrase].text.len();
                let braces = if extends_at(segment, bytes, end) {
                    2
                } else {
                    0
                };
                chosen.push(found);
                follows = end < len && reference[end].0 < literal[end] + braces;
                at = end;
            } else {
                at += 1;
                follows = at < len && reference[at].0 < literal[at];
            }
        }
        let size = literal[0].min(reference[0].0) + delimiters;
        Spelled {
            drops_delimiters: delimiters > 0
                && matches!(chosen[..], [found] if self.phrases[found.phrase].text.len() == len),
            size,
            uses: chosen,
        }
    }

    /// The source with the chosen phrases replaced and defined.
    fn write(
        &self,
        source: &str,
        names: &[String],
        preamble: Preamble,
        symbol_map: &mut SymbolMap,
    ) -> String {
        let mut counts: Vec<(usize, usize)> = (0..self.phrases.len())
            .filter(|&phrase| self.active[phrase])
            .map(|phrase| (0, phrase))
            .collect();
        if counts.is_empty() {
            return source.to_owned();
        }
        let spelled: Vec<Spelled> = (0..self.segments.len())
            .map(|index| self.spell(index, &|phrase| self.name_length(phrase)))
            .collect();
        let mut used = vec![0usize; self.phrases.len()];
        for (index, spelled) in spelled.iter().enumerate() {
            if self.counts(index) {
                for found in &spelled.uses {
                    used[found.phrase] += 1;
                }
            }
        }
        for (count, phrase) in &mut counts {
            *count = used[*phrase];
        }
        counts.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut name_of: HashMap<usize, &str> = HashMap::new();
        for ((_, phrase), name) in counts.iter().zip(names) {
            name_of.insert(*phrase, name);
        }

        let mut edits: Vec<Edit> = Vec::new();
        for (segment, spelled) in self.segments[..self.definitions].iter().zip(&spelled) {
            if spelled.uses.is_empty() {
                continue;
            }
            let (from, len, text) = if spelled.drops_delimiters {
                let name = name_of[&spelled.uses[0].phrase];
                let text = format!("${}{name}", segment.namespace);
                (segment.outer.start, segment.outer.len(), text)
            } else {
                let text = self.replaced(segment, &spelled.uses, &name_of);
                (segment.start, segment.text.len(), text)
            };
            edits.push((from, len, text));
            for found in &spelled.uses {
                let phrase = &self.phrases[found.phrase].text;
                let map = match segment.place {
                    Place::Head => &mut symbol_map.command_aliases,
                    Place::Argument => &mut symbol_map.argument_aliases,
                    Place::Quoted => &mut symbol_map.string_aliases,
                };
                map.insert(phrase.clone(), name_of[&found.phrase].to_owned());
            }
        }

        // Definitions that use others come after them: a phrase only holds
        // shorter ones.
        let mut plain: Vec<(&str, &str)> = Vec::new();
        let mut nested: Vec<(usize, String)> = Vec::new();
        for &(_, phrase) in &counts {
            let index = self.definitions + phrase;
            let segment = &self.segments[index];
            let name = name_of[&phrase];
            let text = self.replaced(segment, &spelled[index].uses, &name_of);
            let bare = !text.contains(|c: char| c.is_whitespace() || c == ';');
            let text = if bare { text } else { format!("\"{text}\"") };
            if spelled[index].uses.is_empty() || text.len() >= braced(&segment.text).len() {
                plain.push((name, &segment.text));
            } else {
                nested.push((segment.text.len(), format!("set {name} {text};")));
            }
        }
        nested.sort();
        let mut out = preamble.write(&plain);
        for (_, definition) in nested {
            out.push_str(&definition);
        }
        out.push_str(&apply_edits(source, edits));
        out
    }

    /// A segment's text with `uses` written as references.
    fn replaced(&self, segment: &Segment, uses: &[Use], names: &HashMap<usize, &str>) -> String {
        let bytes = segment.text.as_bytes();
        let mut out = String::new();
        let mut at = 0;
        for (i, found) in uses.iter().enumerate() {
            out.push_str(&segment.text[at..found.start]);
            at = found.start + self.phrases[found.phrase].text.len();
            let name = names[&found.phrase];
            let adjoins = uses.get(i + 1).is_some_and(|next| next.start == at);
            let _ = if !adjoins && extends_at(segment, bytes, at) {
                write!(out, "${{{}{name}}}", segment.namespace)
            } else {
                write!(out, "${}{name}", segment.namespace)
            };
        }
        out.push_str(&segment.text[at..]);
        out
    }
}

struct Spelled {
    size: usize,
    uses: Vec<Use>,
    /// The whole word is one reference, so its quotes or braces go.
    drops_delimiters: bool,
}

/// Whether the byte after a reference that ends at `end` would extend it.
fn extends_at(segment: &Segment, bytes: &[u8], end: usize) -> bool {
    if end == bytes.len() {
        segment.extends
    } else {
        // One byte settles it, or a colon that may start a `::`.
        matches!(bytes[end], b'(' | b':' | b'_')
            || bytes[end].is_ascii_alphanumeric()
            || !bytes[end].is_ascii()
    }
}

/// Whether `text` means itself between double quotes.
fn quotable(text: &str) -> bool {
    !text.contains(['"', '\\', '$', '[', ']'])
}

/// Whether `text` is a word of its own as it stands.
fn is_bare(text: &str) -> bool {
    !text.is_empty() && !text.contains(|c: char| c.is_whitespace() || "\"{}[]$\\;#".contains(c))
}

/// `text` as one literal word or list element.
fn braced(text: &str) -> String {
    if is_bare(text) {
        text.to_owned()
    } else {
        format!("{{{text}}}")
    }
}

/// How several variables are set at once.
#[derive(Clone, Copy)]
enum Preamble {
    /// `lassign`, from Tcl 8.5.
    Lassign,
    /// `foreach … break`, which every release has.
    Foreach,
}

impl Preamble {
    fn of(dialect: &tcl_dialect::DialectProfile) -> Self {
        if matches!(
            super::authoring_query(dialect).core.nearest(),
            Some((Family::Tcl, Some(release)))
                if TclVersion::from_version_string(release).is_some_and(|v| v >= TclVersion::V8_5)
        ) {
            Self::Lassign
        } else {
            Self::Foreach
        }
    }

    /// The shortest commands that give each name its text.
    fn write(self, definitions: &[(&str, &str)]) -> String {
        let mut each = String::new();
        for (name, text) in definitions {
            let _ = write!(each, "set {name} {};", braced(text));
        }
        let join = |part: fn(&(&str, &str)) -> String| {
            definitions.iter().map(part).collect::<Vec<_>>().join(" ")
        };
        let names = join(|(name, _)| (*name).to_owned());
        let values = join(|(_, text)| braced(text));
        let together = match self {
            Self::Lassign => format!("lassign {{{values}}} {names};"),
            Self::Foreach => format!("foreach {{{names}}} {{{values}}} break;"),
        };
        if together.len() < each.len() {
            together
        } else {
            each
        }
    }
}
