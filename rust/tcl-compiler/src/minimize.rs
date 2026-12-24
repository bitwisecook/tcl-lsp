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

//! The smallest document that still reports a diagnostic: the one reducer
//! behind `tcl minimize` and `tcl-lsp.minimizeDiagnostic`.
//!
//! Delta debugging over lines, then a dedent and, when asked, a rename of the
//! user's variables to short names; each step is kept only when the
//! diagnostic still fires. The oracle is the analysis that reported it: the
//! same dialect and the same spec packs, so a diagnostic a pack raises can be
//! reduced too. The question is membership only ("does CODE fire?"), so the
//! order diagnostics come out in does not matter.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use tcl_lexer::{Lexer, LexerConfig, SourceMap, TokenType};
use tcl_registry::{ArgRole, CommandRegistry, InvocationArguments};

use crate::analyser::Analyser;
use crate::analyser::utils::RecoveryKnownCommands;
use crate::environment_ingress::{DocumentEnvironment, analysis_registry, resolve_environment};
use crate::registry_invocation::segmented_command_arguments;
use crate::segmenter::{SegmentedCommand, segment_with_recovery};

/// Analyses one reduction may run while searching, so a pathological
/// document cannot hold a worker. The checks that decide whether the code
/// fires at all, and whether the result reproduces, are not counted.
pub const MAX_ANALYSES: usize = 1000;

/// What to reduce, and under which analysis.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The diagnostic code that has to keep firing.
    pub code: &'a str,
    /// The dialect the document is analysed under, as `Analyser::analyse`
    /// takes it.
    pub dialect: &'a str,
    /// The spec-pack set the analysis layers on (`PackSet::key`); `0` for
    /// none.
    pub pack_overlay: u64,
    /// The declared encoding the document was decoded with, if any.
    pub source_encoding: Option<tcl_dialect::DeclaredEncoding>,
    /// Rename the user's variables to short names, when that still fires.
    pub rename: bool,
}

/// A reproducer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Minimized {
    /// The reduced document, one `\n` after each line.
    pub source: String,
    /// Lines in the document reduced.
    pub original_lines: usize,
    /// Lines in `source`.
    pub reduced_lines: usize,
    /// Whether the user's variable names were shortened.
    pub renamed: bool,
    /// Whether `source` still raises the code. False only when a step the
    /// oracle accepted does not survive being written back out as a file.
    pub reproduces: bool,
}

/// Reduce `source` to the fewest lines that still report `request.code`, or
/// `None` when it does not report that code at all.
#[must_use]
pub fn minimize(source: &str, request: &Request<'_>) -> Option<Minimized> {
    reduce(source, request, MAX_ANALYSES)
}

fn reduce(source: &str, request: &Request<'_>, budget: usize) -> Option<Minimized> {
    let source = tcl_lexer::normalise_lone_cr(source);
    let oracle = Oracle {
        request,
        budget: Cell::new(budget),
    };
    if !oracle.fires(&source) {
        return None;
    }
    let lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let original_lines = lines.len();

    let mut reduced = ddmin(lines, &|units: &[String]| oracle.search(&units.join("\n"))).join("\n");
    let dedented = dedent(&reduced);
    if dedented != reduced && oracle.search(&dedented) {
        reduced = dedented;
    }
    let mut renamed = false;
    if request.rename {
        let environment = resolve_environment(request.dialect);
        let keyed =
            DocumentEnvironment::keyed_versions(&tcl_dialect::LibraryVersionOverrides::default());
        let registry = analysis_registry(&environment, &keyed, request.pack_overlay);
        let edits = collect_rename_edits(
            &reduced,
            LexerConfig::for_file_grammar(environment.grammar()),
            registry.commands(),
        );
        if !edits.is_empty() {
            let candidate = apply_edits(&reduced, &edits);
            if oracle.search(&candidate) {
                reduced = candidate;
                renamed = true;
            }
        }
    }

    let reduced_lines = reduced.lines().count();
    let source = format!("{reduced}\n");
    Some(Minimized {
        reproduces: oracle.fires(&source),
        source,
        original_lines,
        reduced_lines,
        renamed,
    })
}

struct Oracle<'a> {
    request: &'a Request<'a>,
    budget: Cell<usize>,
}

impl Oracle<'_> {
    /// Whether the code fires on `source`.
    fn fires(&self, source: &str) -> bool {
        Analyser::new()
            .with_pack_overlay(self.request.pack_overlay)
            .with_source_encoding(self.request.source_encoding)
            .analyse(source, self.request.dialect)
            .diagnostics
            .iter()
            .any(|d| d.code.as_str() == self.request.code)
    }

    /// [`Self::fires`] within the search budget; past it, every candidate is
    /// refused, which ends the search with what it has.
    fn search(&self, source: &str) -> bool {
        let Some(left) = self.budget.get().checked_sub(1) else {
            return false;
        };
        self.budget.set(left);
        self.fires(source)
    }
}

/// Zeller's ddmin: the smallest sublist of `units` for which `test` holds,
/// one-minimal when the test is monotone.
fn ddmin(mut units: Vec<String>, test: &impl Fn(&[String]) -> bool) -> Vec<String> {
    let mut n = 2_usize;
    while units.len() >= 2 {
        let chunk = (units.len() / n).max(1);
        let mut removed_any = false;
        let mut i = 0_usize;
        while i < units.len() {
            let mut complement = Vec::with_capacity(units.len());
            complement.extend_from_slice(&units[..i]);
            complement.extend_from_slice(&units[(i + chunk).min(units.len())..]);
            if !complement.is_empty() && test(&complement) {
                units = complement;
                n = n.saturating_sub(1).max(2);
                removed_any = true;
                break;
            }
            i += chunk;
        }
        if !removed_any {
            if n >= units.len() {
                break;
            }
            n = (n * 2).min(units.len());
        }
    }
    units
}

/// The arguments of `cmd` that name a variable rather than hold a value, as
/// the registry gives the command's roles, so a rename rewrites them
/// alongside `$` references.
fn variable_name_positions(commands: &CommandRegistry, cmd: &SegmentedCommand) -> Vec<usize> {
    let Some(name) = cmd.texts.first() else {
        return Vec::new();
    };
    let words = segmented_command_arguments(cmd);
    [ArgRole::VarWrite, ArgRole::VarRead, ArgRole::VarCell]
        .into_iter()
        .filter_map(|role| {
            commands.arg_indices_for_role_words(name, InvocationArguments::structured(&words), role)
        })
        .flatten()
        .collect()
}

/// Short names for the user's variables. A name Tcl or a class system gives
/// meaning to keeps its spelling: a special variable the registry lists
/// (`env`, `argv`, `errorInfo`, …), or a variable a class system the
/// document uses makes implicit in its bodies (snit's `self`, itcl's `this`).
struct Renamer<'a> {
    commands: &'a CommandRegistry,
    implicit: HashSet<&'static str>,
    seen: HashMap<String, String>,
}

impl<'a> Renamer<'a> {
    fn new(commands: &'a CommandRegistry, cmds: &[SegmentedCommand]) -> Self {
        let implicit = cmds
            .iter()
            .filter_map(|cmd| commands.get(cmd.texts.first()?)?.definition_body)
            .flat_map(|grammar| grammar.implicit_vars.iter().copied())
            .collect();
        Self {
            commands,
            implicit,
            seen: HashMap::new(),
        }
    }

    /// The next short name (`a` … `z`, `a1` …) for `name`, or `None` for a
    /// name that keeps its spelling.
    fn short_for(&mut self, name: &str) -> Option<String> {
        if name.is_empty()
            || name.contains("::")
            || name.starts_with(|c: char| c.is_ascii_digit())
            || self.implicit.contains(name)
            || self.commands.special_var(name).is_some()
        {
            return None;
        }
        if let Some(existing) = self.seen.get(name) {
            return Some(existing.clone());
        }
        let idx = self.seen.len();
        let letter = char::from(b'a' + u8::try_from(idx % 26).expect("idx % 26 is 0..26"));
        let suffix = idx / 26;
        let short = if suffix == 0 {
            letter.to_string()
        } else {
            format!("{letter}{suffix}")
        };
        self.seen.insert(name.to_owned(), short.clone());
        Some(short)
    }
}

/// `(start, end, new_text)` byte edits renaming the user's variables: `$`
/// and `${}` references (the base name) and the arguments that name one.
fn collect_rename_edits(
    source: &str,
    config: LexerConfig,
    commands: &CommandRegistry,
) -> Vec<(usize, usize, String)> {
    let mut edits = Vec::new();
    let sm = SourceMap::new(source);
    // Only the shape of each command matters here, so no command is known
    // and the recovery diagnostics are dropped.
    let (cmds, _) = segment_with_recovery(source, config, &RecoveryKnownCommands::default());
    let mut renamer = Renamer::new(commands, &cmds);

    if let Ok(tokens) = Lexer::with_config(source, config).tokenise_all() {
        for tok in tokens.iter().filter(|tok| tok.kind == TokenType::Var) {
            let inner = sm.token_text(*tok);
            let base = inner.split('(').next().unwrap_or(inner);
            if let Some(short) = renamer.short_for(base) {
                let name_start = tok.span.start() as usize + tok.content_offset as usize;
                edits.push((name_start, name_start + base.len(), short));
            }
        }
    }

    for cmd in &cmds {
        let args = cmd.argv.get(1..).unwrap_or_default();
        let positions = variable_name_positions(commands, cmd);
        for atok in positions.iter().filter_map(|&pos| args.get(pos)) {
            // A bare literal name only: not substituted, quoted, or braced.
            if atok.kind != TokenType::Esc {
                continue;
            }
            let text = sm.token_text(*atok);
            if text.contains('(') {
                continue;
            }
            if let Some(short) = renamer.short_for(text) {
                let start = atok.span.start() as usize;
                edits.push((start, start + text.len(), short));
            }
        }
    }
    edits
}

/// Apply non-overlapping `(start, end, text)` edits, the first of any two on
/// the same span winning.
fn apply_edits(source: &str, edits: &[(usize, usize, String)]) -> String {
    let mut seen = HashSet::new();
    let mut unique: Vec<&(usize, usize, String)> = edits
        .iter()
        .filter(|(s, e, _)| seen.insert((*s, *e)))
        .collect();
    unique.sort_by_key(|(s, _, _)| std::cmp::Reverse(*s));
    let mut out = source.to_owned();
    for (s, e, t) in unique {
        out.replace_range(*s..*e, t);
    }
    out
}

/// Strip the leading whitespace every non-blank line shares.
fn dedent(source: &str) -> String {
    let common = source
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min();
    match common {
        None | Some(0) => source.to_owned(),
        Some(common) => source
            .split('\n')
            .map(|line| {
                if line.trim().is_empty() {
                    line
                } else {
                    strip_leading_indent(line, common)
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// Strip up to `common` bytes of leading whitespace, over whole characters
/// only, so a multibyte indent (U+00A0) is never split.
fn strip_leading_indent(line: &str, common: usize) -> &str {
    let mut end = 0;
    for (i, ch) in line.char_indices() {
        if i >= common || !ch.is_whitespace() {
            break;
        }
        end = i + ch.len_utf8();
    }
    &line[end..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(code: &str) -> Request<'_> {
        Request {
            code,
            dialect: "tcl8.6",
            pack_overlay: 0,
            source_encoding: None,
            rename: false,
        }
    }

    #[test]
    fn a_document_reduces_to_the_line_that_still_reports_the_code() {
        let source = "set a 1\nset b 2\nputs $a\nputs done\n";
        let out = minimize(source, &request("W211")).expect("W211 fires");
        assert_eq!(out.source, "set b 2\n");
        assert_eq!((out.original_lines, out.reduced_lines), (4, 1));
        assert!(out.reproduces && !out.renamed);
    }

    #[test]
    fn renaming_shortens_the_names_when_asked() {
        let source = "set a 1\nset counter 2\nputs $a\n";
        let out = minimize(
            source,
            &Request {
                rename: true,
                ..request("W211")
            },
        )
        .expect("W211 fires");
        assert_eq!(out.source, "set a 2\n");
        assert!(out.renamed && out.reproduces);
    }

    #[test]
    fn a_code_the_document_does_not_report_has_no_reproducer() {
        assert_eq!(minimize("set x 1\nputs $x\n", &request("W211")), None);
    }

    #[test]
    fn a_lone_cr_document_reduces_as_its_newline_twin() {
        let lf = "set a 1\nset b 2\nputs $a\n";
        let cr = lf.replace('\n', "\r");
        assert_eq!(
            minimize(&cr, &request("W211")),
            minimize(lf, &request("W211"))
        );
    }

    #[test]
    fn the_search_stops_at_its_budget_with_a_result_that_still_fires() {
        let source = "set a 1\nset b 2\nputs $a\nputs done\n";
        let none = reduce(source, &request("W211"), 0).expect("W211 fires");
        assert_eq!(none.source, source, "no budget, no reduction");
        assert!(none.reproduces);
        let some = reduce(source, &request("W211"), 2).expect("W211 fires");
        assert!(some.reproduces);
        assert!(some.reduced_lines < some.original_lines, "{some:?}");
    }

    fn renamed(source: &str) -> String {
        let environment = resolve_environment("tcl8.6");
        let keyed =
            DocumentEnvironment::keyed_versions(&tcl_dialect::LibraryVersionOverrides::default());
        let registry = analysis_registry(&environment, &keyed, 0);
        let edits = collect_rename_edits(
            source,
            LexerConfig::for_file_grammar(environment.grammar()),
            registry.commands(),
        );
        apply_edits(source, &edits)
    }

    #[test]
    fn the_registry_says_which_words_name_a_variable() {
        assert_eq!(
            renamed("scan $input %d count\nincr count\nputs $count\n"),
            "scan $a %d b\nincr b\nputs $b\n"
        );
        assert_eq!(
            renamed("lassign {1 2} first second\nputs $second\n"),
            "lassign {1 2} b a\nputs $a\n"
        );
        // An `upvar` otherVar names the cell it links (#2259).
        assert_eq!(
            renamed("set total 0\nupvar 0 total t\nincr t\nputs $total\n"),
            "set a 0\nupvar 0 a b\nincr b\nputs $a\n"
        );
    }

    #[test]
    fn ddmin_keeps_the_smallest_satisfying_subset() {
        let units: Vec<String> = ["a", "b", "x", "c"].map(str::to_owned).to_vec();
        assert_eq!(
            ddmin(units, &|u: &[String]| u.iter().any(|l| l == "x")),
            ["x"]
        );
        let both: Vec<String> = ["a", "b"].map(str::to_owned).to_vec();
        assert_eq!(ddmin(both, &|u: &[String]| u.len() == 2), ["a", "b"]);
    }

    #[test]
    fn dedent_strips_only_the_shared_indent() {
        assert_eq!(dedent("    a\n      b\n"), "a\n  b\n");
        assert_eq!(dedent("a\n    b"), "a\n    b");
        assert_eq!(dedent("  a\n\n  b"), "a\n\nb");
    }

    #[test]
    fn dedent_never_splits_a_multibyte_indent() {
        let out = dedent(" a\n\u{a0}b");
        assert!(out.contains('a') && out.contains('b'), "{out:?}");
        assert_eq!(strip_leading_indent("\u{a0}b", 1), "b");
        assert_eq!(strip_leading_indent("  x", 2), "x");
        assert_eq!(strip_leading_indent("x", 4), "x");
    }

    #[test]
    fn edits_apply_right_to_left_and_the_first_on_a_span_wins() {
        let edits = vec![
            (0, 1, "X".to_owned()),
            (4, 5, "Y".to_owned()),
            (0, 1, "Z".to_owned()),
        ];
        assert_eq!(apply_edits("abcde", &edits), "XbcdY");
    }

    #[test]
    fn names_tcl_or_a_class_system_gives_meaning_keep_their_spelling() {
        assert_eq!(
            renamed("set count 1\nputs $env(HOME) $argv $count $::ns::v ${1abc}\n"),
            "set a 1\nputs $env(HOME) $argv $a $::ns::v ${1abc}\n"
        );
        assert_eq!(
            renamed("snit::type t {}\nputs $self $selfns $other\n"),
            "snit::type t {}\nputs $self $selfns $a\n"
        );
    }
}
