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
//! Bracket expressions and class shorthands.

use super::{
    BracketLiteralMember, CharSet, Chr, ClassKind, Err, Node, Parser, REG_ICASE, REG_NLSTOP,
    REG_ULOCALE, REG_UUNPORT, Span, Tok, collating_element,
};

impl Parser<'_> {
    /// `\d \D \s \S \w \W` at the atom level → a `Set` node.
    pub(super) fn shorthand_set(&self, letter: i64) -> Node {
        let nocase = self.cflags & REG_ICASE != 0;
        let mut set = CharSet {
            nocase,
            ..CharSet::default()
        };
        match u8::try_from(letter).ok() {
            Some(b'd') => set.classes.push(ClassKind::Digit),
            Some(b'D') => {
                set.classes.push(ClassKind::Digit);
                set.negated = true;
            }
            Some(b's') => set.classes.push(ClassKind::Space),
            Some(b'S') => {
                set.classes.push(ClassKind::Space);
                set.negated = true;
            }
            Some(b'w') => {
                set.classes.push(ClassKind::Alnum);
                set.ranges.push((u32::from(b'_'), u32::from(b'_')));
            }
            Some(b'W') => {
                set.classes.push(ClassKind::Alnum);
                set.ranges.push((u32::from(b'_'), u32::from(b'_')));
                set.negated = true;
            }
            _ => {}
        }
        Node::Set(set)
    }

    /// Parse a bracket expression `[...]` (the `[` token is current). `negated`
    /// is the `[^...]` form. On return the current token is `]`.
    pub(super) fn bracket(
        &mut self,
        negated: bool,
        literals: &mut Option<Vec<BracketLiteralMember>>,
    ) -> Node {
        let nocase = self.cflags & REG_ICASE != 0;
        let mut set = CharSet {
            negated,
            nocase,
            exclude_newline: negated && (self.cflags & REG_NLSTOP != 0),
            ..CharSet::default()
        };
        self.next(); // consume '['
        while !self.see(Tok::CloseBrack) && !self.see(Tok::Eos) {
            self.brackpart(&mut set, literals);
            if self.iserr() {
                return Node::Empty;
            }
        }
        Node::Set(set)
    }

    fn brackpart(&mut self, set: &mut CharSet, literals: &mut Option<Vec<BracketLiteralMember>>) {
        if literals.is_some() && !self.see(Tok::Plain) {
            *literals = None;
        }
        match self.nexttype {
            Tok::Range => {
                self.fail(Err::Erange);
            }
            Tok::Plain => {
                let start = self.token_start;
                let startc = self.nextvalue as Chr;
                let literal_span = literals.as_ref().map(|_| self.token_span());
                self.next();
                if !self.see(Tok::Range) {
                    set.ranges.push((startc, startc));
                    if let (Some(members), Some(span)) = (literals.as_mut(), literal_span) {
                        members.push(BracketLiteralMember {
                            character: startc,
                            span,
                        });
                    }
                    return;
                }
                *literals = None;
                self.next(); // consume '-'
                self.bracket_range_end(set, startc, start);
            }
            Tok::Shorthand => {
                let letter = self.nextvalue;
                self.next();
                Self::add_shorthand_to_set(set, letter);
            }
            Tok::Cclass => {
                let opener = self.token_span();
                let (name, span) = self.scan_class_name();
                if self.iserr() {
                    self.locate_unclosed(Err::Ebrack, opener);
                    return;
                }
                match ClassKind::from_name(&name) {
                    Some(mut k) => {
                        // Under -nocase, C Tcl's `cclass()` remaps CC_UPPER /
                        // CC_LOWER to CC_ALPHA — *letters*, not alnum. Folding to
                        // `Alnum` instead would wrongly match digits under
                        // `-nocase`, diverging from tclsh.
                        if set.nocase && matches!(k, ClassKind::Lower | ClassKind::Upper) {
                            k = ClassKind::Alpha;
                        }
                        set.classes.push(k);
                    }
                    None => self.fail_at(Err::Ectype, span),
                }
            }
            Tok::Collel => {
                let start = self.token_start;
                let (chars, span) = self.scan_collating();
                if self.iserr() {
                    return;
                }
                if chars.len() > 1 {
                    // A named collating element is locale-dependent.
                    self.note(REG_ULOCALE);
                }
                let Some(startc) = collating_element(&chars) else {
                    self.fail_at(Err::Ecollate, span);
                    return;
                };
                if !self.see(Tok::Range) {
                    set.ranges.push((startc, startc));
                    return;
                }
                self.next();
                self.bracket_range_end(set, startc, start);
            }
            Tok::Eclass => {
                let (chars, span) = self.scan_collating();
                if self.iserr() {
                    return;
                }
                let Some(c) = collating_element(&chars) else {
                    self.fail_at(Err::Ecollate, span);
                    return;
                };
                // Equivalence class — without locale data this is just {c}.
                set.ranges.push((c, c));
            }
            _ => self.fail(Err::Assert),
        }
    }

    fn bracket_range_end(&mut self, set: &mut CharSet, startc: Chr, start: usize) {
        let endc = match self.nexttype {
            Tok::Plain | Tok::Range => {
                let c = self.nextvalue as Chr;
                self.next();
                c
            }
            Tok::Collel => {
                let (chars, span) = self.scan_collating();
                if self.iserr() {
                    return;
                }
                if let Some(c) = collating_element(&chars) {
                    c
                } else {
                    self.fail_at(Err::Ecollate, span);
                    return;
                }
            }
            _ => {
                self.fail(Err::Erange);
                return;
            }
        };
        if startc > endc {
            self.fail_at(
                Err::Erange,
                Span {
                    start,
                    end: self.token_start,
                },
            );
            return;
        }
        if startc != endc {
            self.note(REG_UUNPORT);
        }
        set.ranges.push((startc, endc));
    }

    fn add_shorthand_to_set(set: &mut CharSet, letter: i64) {
        // Inside [], only d/s/w are reachable (lexer rejects D/S/W).
        match u8::try_from(letter).ok() {
            Some(b'd') => set.classes.push(ClassKind::Digit),
            Some(b's') => set.classes.push(ClassKind::Space),
            Some(b'w') => {
                set.classes.push(ClassKind::Alnum);
                set.ranges.push((u32::from(b'_'), u32::from(b'_')));
            }
            _ => {}
        }
    }

    /// Read the name inside `[:`…`:]` (current token is `Cclass`). Leaves the
    /// token after the closing `:]`.
    fn scan_class_name(&mut self) -> (String, Span) {
        let start = self.now;
        self.next(); // consume the Cclass marker
        let mut s = String::new();
        while self.see(Tok::Plain) {
            if let Some(c) = char::from_u32(self.nextvalue as u32) {
                s.push(c);
            }
            self.next();
        }
        let span = Span {
            start,
            end: self.token_start,
        };
        self.next(); // consume END
        (s, span)
    }

    /// Read the codepoints inside `[.`…`.]` / `[=`…`=]`.
    fn scan_collating(&mut self) -> (Vec<Chr>, Span) {
        let opener = self.token_span();
        let start = self.now;
        self.next(); // consume the marker
        let mut v = Vec::new();
        while self.see(Tok::Plain) {
            v.push(self.nextvalue as Chr);
            self.next();
        }
        let span = Span {
            start,
            end: self.token_start,
        };
        self.next(); // consume END
        (v, if span.start == span.end { opener } else { span })
    }
}
