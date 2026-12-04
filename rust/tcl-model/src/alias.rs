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

//! Command-alias detection and resolution.
//!
//! Used by the lowerer to resolve command names through the alias table,
//! and the compiler's bridge from **source words** to the registry's one
//! command-table transition vocabulary.
//!
//! Command-table transitions come from registry invocation facts.

use std::collections::HashMap;
use tcl_registry::facts::FactView;

use tcl_registry::{InvocationWord, InvocationWords, StateTransitions, TransitionSubject};

use tcl_syntax::naming::{is_dynamic_word, resolve_command_with};

/// Classify one reconstructed source word for the registry's structured
/// invocation view.
///
/// A word carrying a `$` substitution or a `[…]` command substitution has
/// no statically known Tcl value, so it becomes
/// [`InvocationWord::Dynamic`] and every subject the registry derives from
/// it is a typed unknown.
#[must_use]
pub fn source_word(text: &str) -> InvocationWord<'_> {
    if is_dynamic_word(text) {
        InvocationWord::Dynamic
    } else {
        InvocationWord::Literal(text)
    }
}

/// The command-table transitions `head args…` establishes, read from the
/// registry under its own profile's command surface.
///
/// This is the compiler's door onto
/// [`CommandRegistry::command_binding_transitions`] for a call whose words
/// are reconstructed source text rather than IR word expressions (the IR
/// path resolves its own structured words through
/// binding's registry invocation adapter).
#[must_use]
pub fn command_table_transitions(
    registry: FactView<'_>,
    head: &str,
    args: &[String],
) -> StateTransitions {
    let words: Vec<InvocationWord<'_>> = args.iter().map(|arg| source_word(arg)).collect();
    command_table_transitions_for_words(
        registry,
        InvocationWords::structured(InvocationWord::Literal(head), &words),
    )
}

/// Preserve a source caller's already selected Literal/Dynamic/Expanded word
/// facets through the same transition bridge. This supplies Registry transition
/// vocabulary only; original naming, lookup and execution purposes stay separate.
#[must_use]
pub fn command_table_transitions_for_words(
    registry: FactView<'_>,
    words: InvocationWords<'_>,
) -> StateTransitions {
    registry.command_binding_transitions(words)
}

/// Whether a transition's interpreter-path subject names the **current**
/// interpreter — the empty path.
///
/// A brace-quoted empty word's Tcl value is the empty string; a source-word
/// reconstruction that kept the braces spells the same value `{}`, so both
/// are the current interpreter. A dynamic path is not: the caller must
/// widen rather than assume.
#[must_use]
pub fn is_current_interpreter(subject: &TransitionSubject) -> bool {
    matches!(subject.literal(), Some("" | "{}"))
}

/// The source word a transition subject came from.
///
/// A literal subject *is* its word. A typed unknown carries the post-head
/// argument index it came from, so a consumer that must still inspect the
/// **written** word — a dynamic-name overlap test such as
/// `${ns}::define::$method` versus `::string` — recovers it here rather
/// than re-deriving the argument layout for itself.
#[must_use]
pub fn subject_word<'a>(subject: &'a TransitionSubject, args: &'a [String]) -> Option<&'a str> {
    subject
        .literal()
        .or_else(|| args.get(subject.argument_index()?).map(String::as_str))
}

/// Alias store: qualified name → (target command, prepended args).
pub type CommandAliasMap = HashMap<String, (String, Vec<String>)>;

/// Compatibility lookup in an authored C alias table, without path or
/// competing-command facts. Native callers use the retained source binding.
#[must_use]
pub fn resolve_alias(
    cmd_name: &str,
    aliases: &CommandAliasMap,
    namespace: &str,
) -> Option<(String, Vec<String>)> {
    let selected = resolve_command_with::<&str, _>(namespace, &[], cmd_name, |candidate| {
        aliases.contains_key(candidate)
    })?;
    aliases.get(&selected).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_global() {
        let mut aliases = CommandAliasMap::new();
        aliases.insert("::myalias".into(), ("puts".into(), vec![]));
        let result = resolve_alias("myalias", &aliases, "::");
        assert_eq!(result, Some(("puts".into(), vec![])));
    }

    #[test]
    fn resolve_qualified() {
        let mut aliases = CommandAliasMap::new();
        aliases.insert("::ns::cmd".into(), ("target".into(), vec!["a".into()]));
        let result = resolve_alias("::ns::cmd", &aliases, "::");
        assert_eq!(result, Some(("target".into(), vec!["a".into()])));
    }

    #[test]
    fn resolve_namespace_local() {
        let mut aliases = CommandAliasMap::new();
        aliases.insert("::ns::cmd".into(), ("target".into(), vec![]));
        // When in ::ns namespace, unqualified "cmd" should resolve.
        let result = resolve_alias("cmd", &aliases, "::ns");
        assert_eq!(result, Some(("target".into(), vec![])));
    }

    #[test]
    fn resolve_not_found() {
        let aliases = CommandAliasMap::new();
        assert!(resolve_alias("nope", &aliases, "::").is_none());
    }
}
