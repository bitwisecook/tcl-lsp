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

//! What the iRules beside a document may do with its variables and procs.
//!
//! The iRules of one virtual server share their connection's variables, and
//! any iRule may `call` a proc of another. One file is therefore never proof
//! that a value is unread, a name unset or a proc unused (#3453).

use std::sync::Arc;

use tcl_registry::CommandRegistry;

use crate::compilation_unit::{CompilationUnit, WHEN_HANDLER_PREFIX};
use crate::unseen_effects::Policy;

/// The iRules that can run beside a document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum OtherIrules {
    /// They are not known, so any of them may use any name.
    #[default]
    Unknown,
    /// The caller has them all.
    Known(KnownIrules),
}

/// Every other iRule, as text, and whether one computes a name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct KnownIrules {
    sources: Arc<[String]>,
    computes_names: bool,
}

impl OtherIrules {
    /// The document runs alone.
    #[must_use]
    pub fn none() -> Self {
        Self::Known(KnownIrules::default())
    }

    /// `sources` are all the iRules that can run beside the document.
    #[must_use]
    pub fn all(
        sources: Vec<String>,
        registry: &CommandRegistry,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Self {
        let computes_names = sources.iter().any(|source| {
            let unit = CompilationUnit::build_for_profile(source, registry, false, dialect);
            unit.procedures.values().any(|body| {
                let effects = body.unseen_effects.view(Policy::Sound);
                effects.may_read_by_name() || effects.may_write_by_name()
            })
        });
        let sources: Vec<String> = sources
            .into_iter()
            .map(|source| with_escapes_read(source, registry, dialect))
            .collect();
        Self::Known(KnownIrules {
            sources: sources.into(),
            computes_names,
        })
    }

    /// Whether the caller has every iRule.
    #[must_use]
    pub const fn is_known(&self) -> bool {
        matches!(self, Self::Known(_))
    }

    /// Whether another iRule may use the variable `name`.
    #[must_use]
    pub fn may_use_variable(&self, name: &str) -> bool {
        match self {
            Self::Unknown => true,
            Self::Known(known) => known.computes_names || known.names(name),
        }
    }

    /// Whether another iRule may call the proc `name`.
    #[must_use]
    pub fn may_call(&self, name: &str) -> bool {
        // A computed `call` target takes its name from text or from data, so
        // it counts as a computed name does.
        self.may_use_variable(name)
    }

    /// Whether another iRule may read what the function `qname` leaves in
    /// `name`. Only an event handler's variables outlive it.
    #[must_use]
    pub fn may_read_after(&self, qname: &str, name: &str) -> bool {
        qname.starts_with(WHEN_HANDLER_PREFIX) && self.may_use_variable(name)
    }
}

impl KnownIrules {
    /// Whether any text holds the base name of `name` as a whole word.
    fn names(&self, name: &str) -> bool {
        let name = crate::naming::normalise_var_name(name).trim_start_matches("::");
        let word = |c: char| c.is_alphanumeric() || c == '_';
        !name.is_empty()
            && self.sources.iter().any(|source| {
                source.match_indices(name).any(|(at, _)| {
                    !source[..at].ends_with(word) && !source[at + name.len()..].starts_with(word)
                })
            })
    }
}

/// `source` followed by its text with the escapes read, as often as there are
/// any: `[set m\ode]` reads `mode`, and `eval` reads escapes once more.
fn with_escapes_read(
    source: String,
    registry: &CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
) -> String {
    let profile = registry.profile().unwrap_or(dialect);
    let escapes = tcl_lexer::LexerConfig::from_grammar(profile.grammar).escapes;
    let mut all = source.clone();
    let mut text = source;
    while let std::borrow::Cow::Owned(read) = tcl_lexer::backslash_subst_in(&text, escapes) {
        all.push('\n');
        all.push_str(&read);
        text = read;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(sources: &[&str]) -> OtherIrules {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        OtherIrules::all(
            sources.iter().map(|&source| source.to_owned()).collect(),
            &registry,
            tcl_dialect::DialectProfile::irules(),
        )
    }

    #[test]
    fn an_unknown_set_may_use_every_name() {
        assert!(OtherIrules::Unknown.may_use_variable("v"));
        assert!(!OtherIrules::none().may_use_variable("v"));
    }

    #[test]
    fn a_known_set_uses_the_names_it_holds() {
        let known = all(&["when HTTP_RESPONSE { log local0. $mode; log local0. $a(k) }"]);
        assert!(known.may_use_variable("mode"));
        assert!(known.may_use_variable("a(other)"));
        assert!(!known.may_use_variable("mod"));
        assert!(!known.may_use_variable("unread"));
    }

    #[test]
    fn a_name_with_escapes_is_the_name_it_reads_as() {
        for body in [
            r"[set m\ode]",
            r"[set \x6dode]",
            r#"[eval "set m\\ode"]"#,
            r#""a\n$mode""#,
        ] {
            let known = all(&[&format!("when HTTP_RESPONSE {{ log local0. {body} }}")]);
            assert!(known.may_use_variable("mode"), "{body}");
            assert!(!known.may_use_variable("unread"), "{body}");
        }
    }

    #[test]
    fn a_computed_name_may_be_any_name() {
        for body in [
            "set n [HTTP::host]; log local0. [set $n]",
            "log local0. [info vars]",
        ] {
            let known = all(&[&format!("when HTTP_RESPONSE {{ {body} }}")]);
            assert!(known.may_use_variable("unread"), "{body}");
        }
    }
}
