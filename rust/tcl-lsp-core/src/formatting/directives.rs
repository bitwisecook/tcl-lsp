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
//! Comments that set formatting options.
//!
//! `# tcl-lsp: format NAME=VALUE …` before the first command sets options for
//! the whole file. `# tcl-lsp: format-begin NAME=VALUE …` sets them for the
//! commands up to `# tcl-lsp: format-end`, or to the end of the script the
//! two stand in. Only a comment on a line of its own, where a command could
//! stand, is one of these. What a comment says outranks every setting.

use std::borrow::Cow;

use tcl_lexer::{Lexer, Span, TokenType};
use tcl_registry::CommandRegistry;

use super::config::{Alignment, FormatterConfig};
use super::options::{FormatOption, OptionScope};
use super::selection::{Document, Script};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Begin,
    End,
}

/// What a formatting comment says.
struct Directive<'c> {
    kind: Kind,
    /// The words behind the keyword.
    entries: Vec<&'c str>,
}

/// Drop `word` from the start of `text`, whatever its case.
fn strip_word<'t>(text: &'t str, word: &str) -> Option<&'t str> {
    let head = text.get(..word.len())?;
    head.eq_ignore_ascii_case(word)
        .then(|| text[word.len()..].trim_start())
}

impl<'c> Directive<'c> {
    fn read(comment: &'c str) -> Option<Self> {
        let text = comment.strip_prefix('#')?.trim_start();
        let text = strip_word(text, "tcl-lsp")?.strip_prefix(':')?;
        // A comment that a backslash continues is one comment.
        let mut words = text.split_whitespace().filter(|word| *word != "\\");
        let keyword = words.next()?;
        let kind = [
            ("format", Kind::File),
            ("format-begin", Kind::Begin),
            ("format-end", Kind::End),
        ]
        .into_iter()
        .find(|(name, _)| keyword.eq_ignore_ascii_case(name))?
        .1;
        Some(Self {
            kind,
            entries: words.collect(),
        })
    }

    /// Set what the comment says in `config`, and give each entry that says
    /// nothing to `refuse`. The other entries count.
    fn apply(&self, config: &mut FormatterConfig, mut refuse: impl FnMut(String)) {
        for entry in &self.entries {
            match FormatOption::read_entry(entry) {
                Ok((option, _))
                    if option.scope == OptionScope::File && self.kind == Kind::Begin =>
                {
                    refuse(format!("`{}` applies to a whole file only", option.setting));
                }
                Ok((option, _))
                    if option.scope == OptionScope::Block && self.kind != Kind::Begin =>
                {
                    refuse(format!(
                        "`{}` applies to a marked block only",
                        option.setting
                    ));
                }
                Ok((option, value)) => {
                    option.set(config, &value);
                    if option.ini == "alignment" {
                        config.alignment_marked =
                            self.kind == Kind::Begin && config.alignment == Alignment::Align;
                    }
                }
                Err(why) => refuse(why),
            }
        }
    }
}

/// The options in force in one script: those it starts with, and those of
/// each block that is open.
pub(super) struct Blocks {
    outer: FormatterConfig,
    open: Vec<FormatterConfig>,
}

impl Blocks {
    pub(super) fn new(outer: FormatterConfig) -> Self {
        Self {
            outer,
            open: Vec::new(),
        }
    }

    pub(super) fn current(&self) -> &FormatterConfig {
        self.open.last().unwrap_or(&self.outer)
    }

    /// Go past `comment`, in a script indented at `level`.
    pub(super) fn pass(&mut self, comment: &str, level: usize) {
        let Some(directive) = Directive::read(comment) else {
            return;
        };
        match directive.kind {
            Kind::File => {}
            Kind::Begin => {
                let mut inner = self.current().clone();
                // The commands of the block stay where the script is.
                inner.rebase_indent(level);
                directive.apply(&mut inner, |_| {});
                self.open.push(inner);
            }
            Kind::End => {
                self.open.pop();
            }
        }
    }
}

/// Whether `comment` is a formatting comment.
pub(super) fn is_directive(comment: &str) -> bool {
    Directive::read(comment).is_some()
}

/// Whether a line of `source` reads as a formatting comment.
#[must_use]
pub fn has_formatting_comment(source: &str) -> bool {
    source.contains(':')
        && source
            .split(['\n', '\r'])
            .any(|line| Directive::read(line.trim_start()).is_some())
}

/// `config` with what the comments before the first command of `source` say
/// for the whole file.
#[must_use]
pub fn file_config<'c>(source: &str, config: &'c FormatterConfig) -> Cow<'c, FormatterConfig> {
    let mut config = Cow::Borrowed(config);
    if !has_formatting_comment(source) {
        return config;
    }
    let source = super::normalise_document_line_endings(source);
    for comment in leading_comments(&source, &config) {
        if let Some(directive) = Directive::read(comment).filter(|one| one.kind == Kind::File) {
            directive.apply(config.to_mut(), |_| {});
        }
    }
    config
}

fn leading_comments<'s>(source: &'s str, config: &FormatterConfig) -> Vec<&'s str> {
    let Ok(tokens) = Lexer::with_config(source, config.lexer_config()).tokenise_all() else {
        return Vec::new();
    };
    tokens
        .iter()
        .take_while(|token| {
            matches!(
                token.kind,
                TokenType::Comment | TokenType::Sep | TokenType::Eol
            )
        })
        .filter(|token| token.kind == TokenType::Comment)
        .filter_map(|token| source.get(token.span.start() as usize..token.span.end() as usize))
        .collect()
}

/// The options in force at byte `offset` of `source`, comments included.
#[must_use]
pub fn config_at(
    source: &str,
    offset: u32,
    config: &FormatterConfig,
    registry: &CommandRegistry,
) -> FormatterConfig {
    let config = file_config(source, config);
    if !has_formatting_comment(source) {
        return config.into_owned();
    }
    Document::with(source, &config, registry, |document| {
        document.config_at(&document.whole(), &config, offset)
    })
}

/// A mistake in a formatting comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveProblem {
    /// The bytes of the comment.
    pub span: Span,
    /// What is wrong with it.
    pub message: String,
}

/// What the formatter can't follow in the formatting comments of `source`.
#[must_use]
pub fn directive_problems(
    source: &str,
    config: &FormatterConfig,
    registry: &CommandRegistry,
) -> Vec<DirectiveProblem> {
    if !has_formatting_comment(source) {
        return Vec::new();
    }
    let mut problems = Vec::new();
    Document::with(source, config, registry, |document| {
        document.check(&document.whole(), &mut problems);
    });
    problems.sort_by_key(|problem| problem.span.start());
    problems
}

impl Document<'_> {
    fn config_at(&self, script: &Script, outer: &FormatterConfig, offset: u32) -> FormatterConfig {
        let mut blocks = Blocks::new(outer.clone());
        let Some(parsed) = self.parsed(script) else {
            return outer.clone();
        };
        for mut command in parsed.commands {
            for comment in command.standalone_comments() {
                if script.start + comment.span.start() < offset {
                    blocks.pass(&comment.text, script.level);
                }
            }
            let Some(span) = command.span() else {
                continue;
            };
            if offset < script.start + span.start() {
                break;
            }
            if offset <= script.start + span.end() {
                return self
                    .scripts_of(&mut command, script)
                    .iter()
                    .find(|inner| (inner.start..=inner.end).contains(&offset))
                    .map_or_else(
                        || blocks.current().clone(),
                        |inner| self.config_at(inner, blocks.current(), offset),
                    );
            }
        }
        blocks.current().clone()
    }

    fn check(&self, script: &Script, problems: &mut Vec<DirectiveProblem>) {
        let Some(mut parsed) = self.parsed(script) else {
            return;
        };
        let mut open: Vec<Span> = Vec::new();
        let place = |span: Span| Span::new(script.start + span.start(), script.start + span.end());
        let mut check = |comment: &super::engine::CommentLine, leading: bool| {
            let Some(directive) = Directive::read(&comment.text) else {
                return;
            };
            let span = place(comment.span);
            let mut report = |message: String| problems.push(DirectiveProblem { span, message });
            match directive.kind {
                Kind::File if leading => {}
                Kind::File => report(
                    "`format` sets options for a file, and stands before its first command; \
                     a block takes `format-begin`"
                        .to_owned(),
                ),
                Kind::Begin => open.push(span),
                Kind::End if open.pop().is_none() => {
                    report("this `format-end` has no `format-begin` in its script".to_owned());
                }
                Kind::End => {}
            }
            directive.apply(&mut self.config.clone(), report);
        };
        for (at, command) in parsed.commands.iter().enumerate() {
            for comment in command.standalone_comments() {
                check(comment, at == 0 && script.level == 0);
            }
        }
        for comment in &parsed.trailing {
            check(comment, parsed.commands.is_empty() && script.level == 0);
        }
        problems.extend(open.into_iter().map(|span| {
            DirectiveProblem {
                span,
                message: "this `format-begin` has no `format-end`, so it counts to the end of its \
                      script"
                    .to_owned(),
            }
        }));
        for command in &mut parsed.commands {
            for inner in self.scripts_of(command, script) {
                self.check(&inner, problems);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::LspRange;
    use crate::formatting::{format_tcl, range_formatting};

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    fn format(source: &str) -> String {
        let registry = registry();
        let config = FormatterConfig::default();
        let once = format_tcl(source, &config, &registry);
        assert_eq!(format_tcl(&once, &config, &registry), once, "{source}");
        once
    }

    fn problems(source: &str) -> Vec<(&str, String)> {
        directive_problems(source, &FormatterConfig::default(), &registry())
            .into_iter()
            .map(|problem| {
                let (start, end) = (problem.span.start() as usize, problem.span.end() as usize);
                (&source[start..end], problem.message)
            })
            .collect()
    }

    #[test]
    fn a_comment_for_the_file_outranks_the_settings() {
        let source = "# tcl-lsp: format indentSize=2\nproc p {} {\nputs 1\n}\n";
        let registry = registry();
        let settings = FormatterConfig {
            indent_size: 8,
            ..FormatterConfig::default()
        };
        assert_eq!(
            format_tcl(source, &settings, &registry),
            "# tcl-lsp: format indentSize=2\nproc p {} {\n  puts 1\n}\n"
        );
    }

    #[test]
    fn a_block_ends_at_its_end_comment_or_with_its_script() {
        assert_eq!(
            format(concat!(
                "proc a {} {\n",
                "# tcl-lsp: format-begin enforceBracedVariables=true\n",
                "if {1} {\nputs $x\n}\n",
                "# tcl-lsp: format-end\n",
                "puts $x\n}\n",
                "proc b {} {\n",
                "# TCL-LSP: Format-Begin enforce_braced_variables=yes\n",
                "puts $x\n}\n",
                "puts $x\n",
            )),
            concat!(
                "proc a {} {\n",
                "    # tcl-lsp: format-begin enforceBracedVariables=true\n",
                "    if {1} {\n        puts ${x}\n    }\n",
                "    # tcl-lsp: format-end\n",
                "    puts $x\n}\n\n",
                "proc b {} {\n",
                "    # TCL-LSP: Format-Begin enforce_braced_variables=yes\n",
                "    puts ${x}\n}\n\n",
                "puts $x\n",
            )
        );
    }

    #[test]
    fn blocks_nest() {
        assert_eq!(
            format(concat!(
                "# tcl-lsp: format-begin enforceBracedVariables=true\n",
                "# tcl-lsp: format-begin enforceBracedExpr=true\n",
                "expr $a + 1\n",
                "# tcl-lsp: format-end\n",
                "expr $a + 1\n",
                "# tcl-lsp: format-end\n",
                "# tcl-lsp: format-end\n",
                "expr $a + 1\n",
            )),
            concat!(
                "# tcl-lsp: format-begin enforceBracedVariables=true\n",
                "# tcl-lsp: format-begin enforceBracedExpr=true\n",
                "expr {${a} + 1}\n",
                "# tcl-lsp: format-end\n",
                "expr ${a} + 1\n",
                "# tcl-lsp: format-end\n",
                "# tcl-lsp: format-end\n",
                "expr $a + 1\n",
            )
        );
    }

    #[test]
    fn a_block_keeps_its_own_level_and_indents_those_below() {
        assert_eq!(
            format(concat!(
                "proc p {} {\n",
                "# tcl-lsp: format-begin indentSize=2\n",
                "if {1} {\nif {2} {\nputs 1\n}\n}\n",
                "# tcl-lsp: format-begin indentStyle=tabs\n",
                "if {1} {\nputs 1\n}\n",
                "}\n",
            )),
            concat!(
                "proc p {} {\n",
                "    # tcl-lsp: format-begin indentSize=2\n",
                "    if {1} {\n      if {2} {\n        puts 1\n      }\n    }\n",
                "    # tcl-lsp: format-begin indentStyle=tabs\n",
                "    if {1} {\n    \tputs 1\n    }\n",
                "}\n",
            )
        );
    }

    #[test]
    fn trailing_blanks_stay_in_a_block_that_keeps_them() {
        let source = concat!(
            "set a [b   \nc]\n",
            "# tcl-lsp: format-begin trimTrailingWhitespace=false\n",
            "set a [b   \nc]\n",
            "# tcl-lsp: format-end\n",
            "set a [b   \nc]\n",
        );
        assert_eq!(
            format(source),
            concat!(
                "set a [b\nc]\n",
                "# tcl-lsp: format-begin trimTrailingWhitespace=false\n",
                "set a [b   \nc]\n",
                "# tcl-lsp: format-end\n",
                "set a [b\nc]\n",
            )
        );
    }

    #[test]
    fn only_a_comment_where_a_command_may_stand_counts() {
        for source in [
            "set t {\n# tcl-lsp: format-begin enforceBracedVariables=true\n}\nputs $x\n",
            "set t \"\n# tcl-lsp: format-begin enforceBracedVariables=true\n\"\nputs $x\n",
            "puts 1 ;# tcl-lsp: format-begin enforceBracedVariables=true\nputs $x\n",
            "puts 1\n# tcl-lsp: format enforceBracedVariables=true\nputs $x\n",
            "# a \\\n# tcl-lsp: format-begin enforceBracedVariables=true\nputs $x\n",
            "# see tcl-lsp: format-begin enforceBracedVariables=true\nputs $x\n",
        ] {
            assert_eq!(format(source), source);
        }
    }

    #[test]
    fn a_continued_comment_is_read_whole() {
        let source = "# tcl-lsp: format \\\n    enforceBracedVariables=true\nputs $x\n";
        assert_eq!(format(source), source.replace("$x", "${x}"));
    }

    #[test]
    fn a_mistake_leaves_the_other_entries_in_force() {
        let source = concat!(
            "# tcl-lsp: format enforceBracedVariables=true indentSize=99 colour=red x\n",
            "puts $x\n",
            "# tcl-lsp: format indentSize=2\n",
            "# tcl-lsp: format-end\n",
            "if {1} {\n",
            "    # tcl-lsp: format-begin lineEnding=crlf\n",
            "    puts $x\n",
            "}\n",
        );
        assert_eq!(format(source), source.replace("$x", "${x}"));
        let first = "# tcl-lsp: format enforceBracedVariables=true indentSize=99 colour=red x";
        let begin = "# tcl-lsp: format-begin lineEnding=crlf";
        let found = problems(source);
        let places: Vec<_> = found.iter().map(|(text, _)| *text).collect();
        assert_eq!(
            places,
            [
                first,
                first,
                first,
                "# tcl-lsp: format indentSize=2",
                "# tcl-lsp: format-end",
                begin,
                begin
            ]
        );
        for (part, (_, message)) in [
            "a number from 1 to 16",
            "`colour`",
            "name=value",
            "before its first command",
            "no `format-begin`",
            "whole file",
            "no `format-end`",
        ]
        .iter()
        .zip(&found)
        {
            assert!(message.contains(part), "{message}");
        }
    }

    #[test]
    fn a_selection_takes_the_options_of_its_place() {
        let source = concat!(
            "# tcl-lsp: format indentSize=2\n",
            "proc p {} {\n",
            "# tcl-lsp: format-begin enforceBracedVariables=true\n",
            "if {1} {\nputs   $x\n}\n",
            "# tcl-lsp: format-end\n",
            "puts   $x\n",
            "}\n",
        );
        for (line, text) in [(4, "    puts ${x}\n"), (7, "  puts $x\n")] {
            let range = LspRange {
                start_line: line,
                start_character: 0,
                end_line: line,
                end_character: 1,
            };
            let edits = range_formatting(source, range, &FormatterConfig::default(), &registry());
            assert_eq!(edits.len(), 1, "{line}");
            assert_eq!(edits[0].new_text, text);
        }
        // From inside the block to behind its end.
        let range = LspRange {
            start_line: 4,
            start_character: 0,
            end_line: 7,
            end_character: 1,
        };
        let edits = range_formatting(source, range, &FormatterConfig::default(), &registry());
        assert_eq!(
            edits[0].new_text,
            "  if {1} {\n    puts ${x}\n  }\n  # tcl-lsp: format-end\n  puts $x\n"
        );
    }

    #[test]
    fn the_options_at_a_place_follow_the_blocks_around_it() {
        let source = concat!(
            "# tcl-lsp: format docstringTagStyle=plain\n",
            "proc a {} {}\n",
            "namespace eval n {\n",
            "    # tcl-lsp: format-begin docstringStyle=body\n",
            "    proc b {} {}\n",
            "    # tcl-lsp: format-end\n",
            "    proc c {} {}\n",
            "}\n",
        );
        for (name, style) in [("a", "none"), ("b", "body"), ("c", "none")] {
            let at = source.find(&format!("proc {name}")).expect(name) + 5;
            let at = u32::try_from(at).expect(name);
            let config = config_at(source, at, &FormatterConfig::default(), &registry());
            assert_eq!(config.docstring_style.setting_name(), style, "{name}");
            assert_eq!(config.docstring_tag_style.setting_name(), "plain");
        }
    }

    #[test]
    fn a_block_in_a_body_says_whether_blanks_at_line_ends_go() {
        for (file, block, before, inside) in [
            (
                "",
                "false",
                "set a [b\n        c]",
                "set a [b   \n        c]",
            ),
            (
                "# tcl-lsp: format trimTrailingWhitespace=false\n",
                "true",
                "set a [b   \n        c]",
                "set a [b\n        c]",
            ),
        ] {
            let body = |command: &str| {
                format!(
                    "{file}proc p {{}} {{\n    \
                     {before}\n    \
                     if {{$x}} {{\n        \
                     {before}\n        \
                     # tcl-lsp: format-begin trimTrailingWhitespace={block}\n        \
                     {command}\n        \
                     # tcl-lsp: format-end\n        \
                     {before}\n    \
                     }}\n    \
                     # tcl-lsp: format-begin trimTrailingWhitespace={block}\n    \
                     {command}\n    \
                     # tcl-lsp: format-end\n    \
                     {before}\n}}\n"
                )
            };
            let source = body("set a [b   \n        c]");
            assert_eq!(format(&source), body(inside), "{block}");
        }
    }

    #[test]
    fn a_selection_behind_the_last_command_sees_the_blocks_above_it() {
        let source = concat!(
            "puts 1\n",
            "# tcl-lsp: format-begin spaceAfterCommentHash=false\n",
            "#one\n",
        );
        let range = LspRange {
            start_line: 2,
            start_character: 0,
            end_line: 2,
            end_character: 1,
        };
        assert_eq!(format(source), source);
        let edits = range_formatting(source, range, &FormatterConfig::default(), &registry());
        assert!(edits.is_empty(), "{edits:?}");
    }

    #[test]
    fn a_selection_changes_only_its_lines_when_a_comment_sets_line_ends_or_tabs() {
        for (option, text) in [
            ("lineEnding=crlf", "    puts $x\r\n"),
            ("indentStyle=tabs", "\tputs $x\n"),
        ] {
            let source =
                format!("# tcl-lsp: format {option}\nproc p {{}} {{\nputs   $x\nputs   $y\n}}\n");
            let range = LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 1,
            };
            let edits = range_formatting(&source, range, &FormatterConfig::default(), &registry());
            let [edit] = &edits[..] else {
                panic!("{option}: {edits:?}");
            };
            assert_eq!(
                (edit.range.start_line, edit.range.end_line),
                (2, 3),
                "{option}"
            );
            assert_eq!(edit.new_text, text, "{option}");
        }
    }
}
