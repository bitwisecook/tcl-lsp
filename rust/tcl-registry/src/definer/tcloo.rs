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

//! `TclOO`: the `oo::class` / `oo::define` member table, built-in object methods, manufacturers and grammars.

use super::{
    DeclaredMemberVisibility, DefinerFamily, DefinitionBodyGrammar, MemberKind, MemberOptionValue,
    MemberReceiver, MemberSpec, OptionalMemberArgument,
};
use crate::ArgRole;
use crate::abbrev::{KeywordTable, PrefixMatching};
use tcl_dialect::model::{SpecSurface, SurfaceQuery, surface_admits};

/// Tcl 9's `method NAME ?EXPORT-FLAG? PARAMS BODY` declaration flags.
///
/// These are intentionally a closed registry vocabulary rather than arbitrary
/// `-word` parsing: Tcl rejects every other spelling at this position.
pub(super) const TCLOO_METHOD_VISIBILITY_OPTIONS: &[MemberOptionValue] = &[
    MemberOptionValue {
        value: "-export",
        role: ArgRole::Option,
        surface: Some(SpecSurface::TCL90_PLUS),
        declared_visibility: Some(DeclaredMemberVisibility::Public),
    },
    MemberOptionValue {
        value: "-private",
        role: ArgRole::Option,
        surface: Some(SpecSurface::TCL90_PLUS),
        declared_visibility: Some(DeclaredMemberVisibility::Private),
    },
    MemberOptionValue {
        value: "-unexport",
        role: ArgRole::Option,
        surface: Some(SpecSurface::TCL90_PLUS),
        declared_visibility: Some(DeclaredMemberVisibility::Unexported),
    },
];

/// The optional `TclOO` method visibility word shared by `TclOO` and Clay.
pub const TCLOO_METHOD_VISIBILITY_ARGUMENT: OptionalMemberArgument = OptionalMemberArgument {
    // The method name is fixed; the optional flag appears before params/body.
    position: 1,
    values: TCLOO_METHOD_VISIBILITY_OPTIONS,
};

/// The `namespace path` a `TclOO` member body runs with — see
/// [`super::DefinitionBodyGrammar::member_body_namespace_path`].
///
/// Exposed on its own so a consumer holding only the analyser's
/// "this frame resolves like a `TclOO` method body" flag (rather than the
/// whole grammar) still reads the path from registry data.
pub const TCLOO_MEMBER_BODY_NAMESPACE_PATH: &[&str] = &["::oo::Helpers"];

/// The commands Tcl creates in a fresh `TclOO` object's private namespace:
/// `info commands [info object namespace $o]::*` answers `my` on tclsh 8.6
/// and `my myclass` on 9.0 and 9.1. Both are listed, so a consumer that does
/// not separate the releases still treats `myclass` as possibly local.
pub const TCLOO_RECEIVER_NAMESPACE_COMMANDS: &[&str] = &["my", TCLOO_OWN_CLASS_COMMAND];

/// The command that calls a method of the object's own class (Tcl 9.0).
pub const TCLOO_OWN_CLASS_COMMAND: &str = "myclass";

/// Which of the two `TclOO` definition vocabularies a word is read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TclOoDefinitionSide {
    /// `oo::define` and a class body.
    Class,
    /// `oo::objdefine`, and `self` inside a class definition.
    Object,
}

impl TclOoDefinitionSide {
    /// The side on which `wrapper` runs the member it wraps.
    #[must_use]
    pub fn wrapped_by(self, wrapper: &MemberSpec) -> Self {
        let receiver = wrapper.wrapper_shift.and_then(|shift| shift.receiver);
        if receiver == Some(MemberReceiver::TypeObject) {
            Self::Object
        } else {
            self
        }
    }

    /// The grammar holds one table for both sides; these words exist on one.
    fn admits(self, member: &MemberSpec) -> bool {
        match member.keyword {
            "class" => self == Self::Object,
            "classmethod"
            | "constructor"
            | "definitionnamespace"
            | "destructor"
            | "initialise"
            | "initialize"
            | "superclass" => self == Self::Class,
            _ => true,
        }
    }
}

impl DefinitionBodyGrammar {
    /// The definition word a full command name stands for: `method` for
    /// `::oo::define::method` or `oo::objdefine::method`, which `oo::define`
    /// and `oo::objdefine` run by name in 8.6.18 and 9.0.4. Any other word is
    /// answered unchanged.
    #[must_use]
    pub fn unqualified_member_keyword<'a>(&self, word: &'a str) -> &'a str {
        if self.family != DefinerFamily::TclOo || !tcl_syntax::naming::is_qualified(word.as_bytes())
        {
            return word;
        }
        let written = tcl_syntax::naming::written_command_parts(word.as_bytes());
        match written.qualifiers.as_slice() {
            [b"oo", b"define" | b"objdefine"] => &word[word.len() - written.simple.len()..],
            _ => word,
        }
    }

    /// The member `word` runs: its exact spelling, or for `TclOO` a unique
    /// prefix (`meth m {} {}`), which `oo::define`'s unknown handler accepts
    /// in 8.6.18 and 9.0.4.
    ///
    /// An exact member the release lacks is still returned, for its W002, but
    /// takes no part in the prefix search. A class made by
    /// `oo::configurable` reads its words in another namespace, which has no
    /// prefix form and also spells `property` as `properties`.
    #[must_use]
    pub fn definition_member(
        &self,
        word: &str,
        side: TclOoDefinitionSide,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static MemberSpec> {
        if self.family != DefinerFamily::TclOo {
            return self.member(word);
        }
        let named = self.unqualified_member_keyword(word);
        if named != word {
            return self.member(named);
        }
        let on_side = |member: &MemberSpec| side.admits(member);
        if let Some(exact) = self
            .members
            .iter()
            .find(|member| on_side(member) && member.keyword == word)
        {
            return Some(exact);
        }
        if !self.property_accessor_methods.is_empty() {
            return (word == "properties")
                .then(|| {
                    self.members
                        .iter()
                        .find(|m| m.kind == MemberKind::FlagKeyed)
                })
                .flatten();
        }
        self.shortened_member(word, |member| {
            on_side(member)
                && member
                    .surface
                    .is_none_or(|surface| surface_admits(surface, dialect.as_ref()))
        })
    }

    /// The one member among those `available` that the shortened `word`
    /// names, as `oo::define`'s unknown handler finds it.
    ///
    /// The handler runs only for a word that is no command, so `for` and
    /// `rename` never stand for `forward` and `renamemethod`.
    pub(super) fn shortened_member(
        &self,
        word: &str,
        available: impl Fn(&MemberSpec) -> bool,
    ) -> Option<&'static MemberSpec> {
        const COMMANDS_BEFORE_MEMBERS: &[&str] = &["for", "rename"];
        if self.family != DefinerFamily::TclOo
            || !self.property_accessor_methods.is_empty()
            || word.is_empty()
            || COMMANDS_BEFORE_MEMBERS.contains(&word)
        {
            return None;
        }
        let keywords = self
            .members
            .iter()
            .filter(|member| member.kind != MemberKind::FlagKeyed && available(member))
            .map(|member| member.keyword);
        let keyword = KeywordTable::new(keywords, PrefixMatching::Enabled)
            .resolve(word)
            .unique()?;
        self.members.iter().find(|member| member.keyword == keyword)
    }
}

/// The class methods that still make an instance of a class that `metaclass`
/// made: `oo::abstract` hides them all and `oo::singleton` keeps `new`.
/// `None` where the metaclass hides nothing. tclsh 9.0.5:
///
/// ```tcl
/// oo::abstract create A; A new          ;# unknown method "new": must be destroy
/// oo::singleton create B; B create b    ;# unknown method "create": must be destroy or new
/// ```
#[must_use]
pub fn tcloo_instance_creators(metaclass: &str) -> Option<&'static [&'static str]> {
    match tcl_syntax::naming::without_leading_colons(metaclass) {
        "oo::abstract" => Some(&[]),
        "oo::singleton" => Some(&["new"]),
        _ => None,
    }
}
