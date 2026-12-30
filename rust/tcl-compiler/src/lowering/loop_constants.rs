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

//! Which variables keep their literal text throughout a loop.
//!
//! The lowerer binds a variable `set` to a braced literal to that text, so it
//! can read `eval $x` as the script it runs. A loop's body, condition and
//! `next` script run again, so a write anywhere in them reaches a use of the
//! variable written before it (#3094).

use std::collections::HashMap;

use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::DeclaredFrameEffects;
use crate::ir_helpers::{CommandWord, tokenise_command_words};

/// Drop from `bound` each variable that `words`, a loop command's arguments,
/// may write: one they spell other than to read it, and every one if they
/// write a computed name. A bound script they run is read as part of them.
pub(super) fn forget_written(
    bound: &mut HashMap<String, String>,
    words: &[String],
    registry: &CommandRegistry,
    config: LexerConfig,
) {
    let mut scan = Scan {
        bound,
        registry,
        config,
        scripts: words.to_vec(),
    };
    let mut read = 0;
    while let Some(text) = scan.scripts.get(read).cloned() {
        if scan.bound.is_empty() {
            return;
        }
        read += 1;
        scan.bound.retain(|name, _| !spells(&text, name));
        if scan.writes_computed_name(&text, 0) {
            scan.bound.clear();
        }
    }
}

struct Scan<'a> {
    bound: &'a mut HashMap<String, String>,
    registry: &'a CommandRegistry,
    config: LexerConfig,
    /// The loop's words, then each bound script they run.
    scripts: Vec<String>,
}

impl Scan<'_> {
    fn writes_computed_name(&mut self, text: &str, depth: u32) -> bool {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return true;
        }
        for words in tokenise_command_words(text, self.config) {
            if let Some(script) = self.bound_script(&words) {
                if !self.scripts.contains(&script) {
                    self.scripts.push(script);
                }
                continue;
            }
            let barrier = crate::dynamic_names::invocation_barrier(
                &words,
                crate::dynamic_names::Commands {
                    registry: self.registry,
                    declared: &DeclaredFrameEffects::default(),
                    global_frame: true,
                    links: None,
                },
                self.config,
            );
            if barrier.writes || barrier.destroys {
                return true;
            }
            for word in &words {
                if word.braced_literal && self.writes_computed_name(&word.text, depth + 1) {
                    return true;
                }
            }
        }
        crate::var_refs::command_subst_texts_with_config(text, self.config)
            .iter()
            .any(|inner| self.writes_computed_name(inner, depth + 1))
    }

    /// The text of the bound variable `words` evaluate, as `eval $x` does.
    fn bound_script(&self, words: &[CommandWord]) -> Option<String> {
        let [head, script] = words else {
            return None;
        };
        self.registry
            .get(&head.text)?
            .frame_effect
            .filter(|effect| {
                effect.layout == tcl_registry::frame_effect::FrameArgLayout::ScriptInCurrentFrame
            })?;
        let name = super::const_var_name(&script.raw, self.config)?;
        self.bound.get(name).cloned()
    }
}

/// Whether `text` holds `name` as a whole word other than in `$name` or
/// `${name}`.
fn spells(text: &str, name: &str) -> bool {
    let part_of_name = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = &text[..at];
        !before.ends_with(part_of_name)
            && !text[at + name.len()..].starts_with(part_of_name)
            && !before.ends_with('$')
            && !before.ends_with("${")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(words: &[&str]) -> Vec<String> {
        let registry = CommandRegistry::build_default();
        let mut bound: HashMap<String, String> = [("x", "puts a"), ("w", "set x 1")]
            .map(|(name, text)| (name.to_owned(), text.to_owned()))
            .into();
        let words: Vec<String> = words.iter().map(|&word| word.to_owned()).collect();
        forget_written(&mut bound, &words, &registry, LexerConfig::default());
        let mut names: Vec<String> = bound.into_keys().collect();
        names.sort();
        names
    }

    #[test]
    fn a_loop_that_only_runs_its_scripts_keeps_them() {
        assert_eq!(
            kept(&["i", "1 2", "eval $x; puts ${x}; set xy 1"]),
            ["w", "x"]
        );
    }

    #[test]
    fn a_write_anywhere_in_the_loop_forgets_the_name() {
        assert_eq!(kept(&["i", "1 2", "eval $x; set x [gets stdin]"]), ["w"]);
        assert_eq!(
            kept(&["set i 0", "$i < 2", "set x b; incr i", "eval $x"]),
            ["w"]
        );
        assert_eq!(kept(&["x", "1 2", "eval $w"]), ["w"]);
    }

    #[test]
    fn a_bound_script_the_loop_runs_is_part_of_it() {
        assert_eq!(kept(&["i", "1 2", "eval $x; eval $w"]), ["w"]);
    }

    #[test]
    fn a_computed_write_forgets_every_name() {
        for body in [
            "eval $x; set $n 1",
            "eval $x; if {$i} {set $n 1}",
            "eval $x; puts [set $n 1]",
            "eval $x; eval $other",
            "eval $x; unset $n",
        ] {
            assert_eq!(kept(&["i", "1 2", body]), [""; 0], "{body}");
        }
    }
}
