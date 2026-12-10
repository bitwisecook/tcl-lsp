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

//! How a target reads source text, over every release a file may run under.

use crate::{DialectProfile, EscapeSyntax, TclVersion};

/// The encoding a target reads a script file in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceEncoding {
    /// Every release the file may run under reads it as UTF-8 (9.0 on).
    Utf8,
    /// Some release reads it in `encoding system`, which follows the locale
    /// (8.4–8.6), or the profile names no release that says otherwise: the
    /// UTF-8 bytes of `é` are two characters under `iso8859-1` (#2129).
    System,
}

/// The release-set view of a [`DialectProfile`] that answers how its target
/// reads source text: in which encoding, under which escape grammars, and so
/// whether a word has one value and whether a value may be written back.
///
/// A profile that names its release reads as that release does. One that
/// names none but stands for the Tcl release ladder
/// ([`DialectProfile::release_ladder`]) reads as every release on it, so a
/// word has a value only where they all decode it alike. Any other profile
/// reads under its own grammar and is not known to read UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceReading {
    encoding: SourceEncoding,
    /// The grammar the document is lexed with.
    escapes: EscapeSyntax,
    /// `escapes`, then the grammar of each release the file may run under,
    /// `escapes` repeated where it names one.
    grammars: [EscapeSyntax; TclVersion::ALL.len() + 1],
}

impl SourceReading {
    /// A reading under the one grammar `escapes`, naming no release: not
    /// known to be UTF-8.
    #[must_use]
    pub const fn of_grammar(escapes: EscapeSyntax) -> Self {
        Self {
            encoding: SourceEncoding::System,
            escapes,
            grammars: [escapes; TclVersion::ALL.len() + 1],
        }
    }

    /// How `profile` reads source; with none, as the permissive default
    /// grammar does, not known to be UTF-8.
    #[must_use]
    pub fn of(profile: Option<&DialectProfile>) -> Self {
        let mut reading = Self::of_grammar(EscapeSyntax::of_profile(profile));
        let Some(profile) = profile else {
            return reading;
        };
        if let Some(release) = profile.runtime_version() {
            if release.reads_source_as_utf8() {
                reading.encoding = SourceEncoding::Utf8;
            }
        } else if let Some(ladder) = profile.release_ladder() {
            for (slot, release) in reading.grammars[1..].iter_mut().zip(ladder) {
                *slot = release.grammar.escapes;
            }
        }
        reading
    }

    /// The encoding the target reads a script file in.
    #[must_use]
    pub const fn encoding(self) -> SourceEncoding {
        self.encoding
    }

    /// Whether `text`, spelled in source, reads as itself under every release
    /// the file may run under: ASCII, or any text where they all read source
    /// as UTF-8. It answers both whether a non-ASCII literal holds the value
    /// the front end decoded and whether a value may be written into
    /// rewritten source: one computed from code points (`format %c 233`)
    /// reads back as its UTF-8 bytes where the script reader follows
    /// `encoding system` (#2129, #2248).
    #[must_use]
    pub fn round_trips(self, text: &str) -> bool {
        self.encoding == SourceEncoding::Utf8 || text.is_ascii()
    }

    /// The escape grammar the document is lexed with.
    #[must_use]
    pub const fn escapes(self) -> EscapeSyntax {
        self.escapes
    }

    /// Each distinct escape grammar a release the file may run under decodes
    /// with, the document's own first: one for a profile that names its
    /// release, 8.4's, 8.6's and 9.0's for one that stands for them all.
    pub fn escape_grammars(self) -> impl Iterator<Item = EscapeSyntax> {
        let grammars = self.grammars;
        grammars
            .into_iter()
            .enumerate()
            .filter(move |&(index, grammar)| !grammars[..index].contains(&grammar))
            .map(|(_, grammar)| grammar)
    }

    /// Whether the releases the file may run under decode escapes under more
    /// than one grammar, so a word with a backslash may have no one value:
    /// `\x41424344` is one character to 8.4 and 8.5 and seven from 8.6
    /// (#2431).
    #[must_use]
    pub fn escapes_may_read_apart(self) -> bool {
        self.escape_grammars().nth(1).is_some()
    }
}

impl DialectProfile {
    /// How this profile's target reads source text ([`SourceReading::of`]).
    #[must_use]
    pub fn source_reading(&self) -> SourceReading {
        SourceReading::of(Some(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(name: &str) -> SourceReading {
        DialectProfile::find(name).expect(name).source_reading()
    }

    /// tclsh 8.4.20, 8.5.19 and 8.6.18 read a script in `encoding system`
    /// (two characters for the UTF-8 bytes of `é` in the C locale); 9.0.5
    /// and 9.1.0 read UTF-8 (one).
    #[test]
    fn a_named_release_reads_in_its_own_encoding() {
        for (name, encoding) in [
            ("tcl8.4", SourceEncoding::System),
            ("tcl8.5", SourceEncoding::System),
            ("tcl8.6", SourceEncoding::System),
            ("tcl9.0", SourceEncoding::Utf8),
            ("tcl9.1", SourceEncoding::Utf8),
        ] {
            assert_eq!(reading(name).encoding(), encoding, "{name}");
            assert!(!reading(name).escapes_may_read_apart(), "{name}");
        }
        assert!(reading("tcl9.0").round_trips("\u{e9}"));
        assert!(!reading("tcl8.6").round_trips("\u{e9}"));
        assert!(reading("tcl8.6").round_trips("e"));
    }

    /// A file that names no release may run under any of 8.4–9.1: it reads
    /// in `encoding system` under some, and under 8.4's, 8.6's and 9.0's
    /// escape grammars (`\x41424344` is one character to tclsh 8.4.20 and
    /// 8.5.19, seven to 8.6.18; `\U0001F600` nine, one U+FFFD, one U+1F600).
    #[test]
    fn a_release_less_profile_reads_as_every_release() {
        let tcl = DialectProfile::plain_tcl().source_reading();
        assert_eq!(tcl.encoding(), SourceEncoding::System);
        assert!(!tcl.round_trips("\u{e9}"));
        assert_eq!(
            tcl.escape_grammars().collect::<Vec<_>>(),
            [
                EscapeSyntax::Tcl90,
                EscapeSyntax::Tcl84,
                EscapeSyntax::Tcl86
            ]
        );
        assert!(tcl.escapes_may_read_apart());
        assert_eq!(SourceReading::of(None).encoding(), SourceEncoding::System);
        assert!(!SourceReading::of(None).escapes_may_read_apart());
    }

    /// A vendor profile reads as the release it runs on: iRules on its
    /// 8.4-derived engine.
    #[test]
    fn a_vendor_profile_reads_as_its_base_release() {
        let irules = DialectProfile::irules().source_reading();
        assert_eq!(irules.encoding(), SourceEncoding::System);
        assert!(!irules.escapes_may_read_apart());
    }
}
