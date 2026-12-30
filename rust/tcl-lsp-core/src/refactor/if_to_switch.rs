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

//! Convert an `if`/`elseif` equality chain to a `switch` statement.

use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::{LexerConfig, LineIndex, TokenType};
use tcl_registry::{ArgRole, CaseListSpec, CommandRegistry};
use tcl_syntax::list::list_element;

use super::{RefactorEdit, Refactoring, find_command_at, reindent_body};
use crate::code_actions::ActionKind;

/// Parsed equality condition: `(var_name, value, negated)`.
struct EqTest {
    var: String,
    value: String,
    negated: bool,
}

/// Parse an equality condition `$var eq "value"` / `"value" eq $var`
/// (including negated string comparisons).
fn parse_eq_test(condition: &str, config: LexerConfig) -> Option<EqTest> {
    let mut cond = condition.trim();

    // Strip outer braces: `{ $x eq "foo" }`.
    if cond.starts_with('{') && cond.ends_with('}') && cond.len() >= 2 {
        cond = cond[1..cond.len() - 1].trim();
    }

    // Negation: `!($x eq "foo")` or `!{$x eq "foo"}`.
    let mut negated = false;
    if let Some(rest) = cond.strip_prefix('!') {
        let inner = rest.trim();
        if inner.len() >= 2
            && ((inner.starts_with('(') && inner.ends_with(')'))
                || (inner.starts_with('{') && inner.ends_with('}')))
        {
            cond = inner[1..inner.len() - 1].trim();
            negated = true;
        }
    }

    if let Some((var, op, value)) = split_var_op_value(cond, config) {
        // registry-axis-ok: irreducible — `op` is the parsed expr comparison
        // operator's own text (`eq`/`ne`), never a command name; it
        // coincides with the bare `::tcl::mathop::ne` registration only by
        // spelling; until never
        let is_ne = op == "ne";
        return Some(EqTest {
            var,
            value: value.trim().to_owned(),
            negated: negated ^ is_ne,
        });
    }
    if let Some((value, op, var)) = split_value_op_var(cond, config) {
        // registry-axis-ok: irreducible — same expr-operator text, not a
        // command name; until never
        let is_ne = op == "ne";
        return Some(EqTest {
            var,
            value: value.trim().to_owned(),
            negated: negated ^ is_ne,
        });
    }
    None
}

/// String equality operators. Numeric equality can match different spellings.
// registry-axis-ok: irreducible — `eq` / `ne` are expr comparison-operator
// spellings (`tcl_syntax::expr::operators`'s own vocabulary), read here as
// parsed condition text; they coincide with `::tcl::mathop::eq` / `ne`'s
// bare registration only by spelling; until never
const OPS: &[&str] = &["eq", "ne"];

/// Split `$var OP value` / `"$var" OP value` → `(var, op, value)`.
fn split_var_op_value(cond: &str, config: LexerConfig) -> Option<(String, String, String)> {
    for op in OPS {
        let needle = format!(" {op} ");
        if let Some(pos) = cond.find(&needle) {
            let lhs = cond[..pos].trim();
            let value = cond[pos + needle.len()..].to_owned();
            if let Some(var) = parse_var_word(lhs, config) {
                return Some((var, (*op).to_owned(), value));
            }
        }
    }
    None
}

/// Split `value OP $var` / `value OP "$var"` → `(value, op, var)`.
fn split_value_op_var(cond: &str, config: LexerConfig) -> Option<(String, String, String)> {
    for op in OPS {
        let needle = format!(" {op} ");
        // Use the *last* occurrence so a value containing the operator
        // text doesn't mis-split (the var is anchored on the right with
        // `$`).
        if let Some(pos) = cond.rfind(&needle) {
            let value = cond[..pos].trim().to_owned();
            let rhs = cond[pos + needle.len()..].trim();
            if let Some(var) = parse_var_word(rhs, config) {
                return Some((value, (*op).to_owned(), var));
            }
        }
    }
    None
}

/// Parse a `$var` / `${var}` / `"$var"` / `"${var}"` word to its bare
/// variable name, or `None`: the word must be one whole scalar reference
/// whose name is plain word characters.
fn parse_var_word(word: &str, config: LexerConfig) -> Option<String> {
    let mut w = word.trim();
    if w.len() >= 2 && w.starts_with('"') && w.ends_with('"') {
        w = &w[1..w.len() - 1];
    }
    let extent = tcl_lexer::whole_var_ref(w, config).filter(|e| e.index.is_none())?;
    let name = extent.name_in(w);
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
        .then(|| name.to_owned())
}

/// The value of a literal operand: the text inside its quotes or braces.
fn literal_text(operand: &str) -> &str {
    let inner = |open, close| operand.strip_prefix(open)?.strip_suffix(close);
    inner('"', '"')
        .or_else(|| inner('{', '}'))
        .unwrap_or(operand)
}

/// Whether the text of argument word *`index`* is the script the command runs:
/// a braced word, or a bare one with nothing to substitute.
fn is_written_script(source: &str, cmd: &SegmentedCommand, index: usize) -> bool {
    cmd.arg_tokens().get(index).is_some_and(|token| {
        token.kind == TokenType::Str
            || (cmd.arg_single_token().get(index) == Some(&true)
                && token.kind == TokenType::Esc
                && source
                    .get(token.span.as_range())
                    .is_some_and(|word| !word.contains(['"', '\\'])))
    })
}

/// Convert an `if`/`elseif` chain at byte offset `cursor` to a `switch`.
///
/// `config` is the document's [`LexerConfig`], threaded into the command
/// search's re-segmentation.
#[must_use]
pub fn if_to_switch(
    source: &str,
    cursor: u32,
    registry: &CommandRegistry,
    line_index: &LineIndex,
    config: LexerConfig,
) -> Option<Refactoring> {
    let cmd = find_command_at(source, cursor, Some("if"), registry, config)?;
    if cmd.is_partial || cmd.expand_word.is_some() {
        return None;
    }

    // Walk the chain through `if`'s own clause grammar — the condition and
    // body of each `if` / `elseif` clause, and the default (`else`, or its
    // optional-keyword bare final body) — rather than comparing keyword
    // spellings by hand; a structural defect (a stray word, a chain the
    // grammar cannot parse) declines the conversion.
    let args: Vec<&str> = cmd.args().iter().map(String::as_str).collect();
    let resolved = registry.resolve_call(cmd.name(), &args, registry.own_surface_query())?;
    let plan = resolved.clause_plan(&args, None)?;
    if plan.defect.is_some() {
        return None;
    }

    // Parse the if/elseif chain: `if cond body ?elseif cond body?... ?else body?`.
    let mut branches: Vec<(String, String)> = Vec::new(); // (value, body)
    let mut else_body: Option<String> = None;
    let mut target_var: Option<String> = None;

    for clause in &plan.clauses {
        let body_index = clause.operand(ArgRole::Body)?;
        if !is_written_script(source, &cmd, body_index) {
            return None;
        }
        let body = args[body_index].to_owned();
        if clause.is_default {
            else_body = Some(body);
            continue;
        }
        let condition = args[clause.operand(ArgRole::Expr)?];

        let parsed = parse_eq_test(condition, config)?;
        match &target_var {
            None => target_var = Some(parsed.var.clone()),
            Some(v) if *v != parsed.var => return None,
            _ => {}
        }
        // An exact switch cannot represent an inequality test.
        if parsed.negated {
            return None;
        }
        let value = literal_text(&parsed.value);
        // The emitted `switch -exact -- $x { … }` uses the braced case-list
        // form, whose patterns are LITERAL. A RHS that carried a substitution
        // in the original `eq` comparison (`$y`, `[cmd]`, a `\`-escape) cannot
        // be reproduced as a literal pattern — the arm would never match — so
        // decline the conversion.
        if value.bytes().any(|b| matches!(b, b'$' | b'[' | b'\\')) {
            return None;
        }
        branches.push((value.to_owned(), body));
    }

    let target_var = target_var?;
    // A last pattern `default` matches every value.
    let ends_in_default = else_body.is_none()
        && branches.last().is_some_and(|(value, _)| {
            CaseListSpec::SWITCH.is_keyword_pattern(value, branches.len() - 1, branches.len())
        });
    if branches.len() < 2 || ends_in_default {
        return None;
    }

    // Build the switch statement.
    let lines: Vec<&str> = source.split('\n').collect();
    let cmd_line = line_index.line_at(cmd.span.start());
    let indent = lines
        .get(cmd_line as usize)
        .map_or("", |l| super::line_indent(l));
    let inner = format!("{indent}    ");

    let mut parts: Vec<String> = vec![format!("switch -exact -- ${target_var} {{")];
    for (value, body) in &branches {
        let body_trimmed = reindent_body(body, &format!("{inner}    "));
        parts.push(format!("{inner}{} {{", list_element(value)));
        parts.push(body_trimmed);
        parts.push(format!("{inner}}}"));
    }
    if let Some(eb) = &else_body {
        let body_trimmed = reindent_body(eb, &format!("{inner}    "));
        parts.push(format!("{inner}default {{"));
        parts.push(body_trimmed);
        parts.push(format!("{inner}}}"));
    }
    parts.push(format!("{indent}}}"));
    let replacement = parts.join("\n");

    let (start, end) = super::command_span_offsets(source, &cmd);
    Some(Refactoring {
        title: format!("Convert to switch on ${target_var}"),
        edits: vec![RefactorEdit {
            start,
            end,
            new_text: replacement,
        }],
        kind: ActionKind::RefactorRewrite,
        data_group: None,
        disabled: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str, cursor: u32) -> Option<Refactoring> {
        let reg = super::super::test_registry();
        let li = LineIndex::new(source);
        if_to_switch(source, cursor, &reg, &li, LexerConfig::default())
    }

    #[test]
    fn simple_eq_chain() {
        let source = "if {$x eq \"a\"} {\n    puts \"alpha\"\n} elseif {$x eq \"b\"} {\n    puts \"beta\"\n} elseif {$x eq \"c\"} {\n    puts \"gamma\"\n}";
        let r = run(source, 0).expect("result");
        assert!(r.title.to_lowercase().contains("switch"));
        let applied = r.apply(source);
        assert!(applied.contains("switch -exact -- $x"), "{applied:?}");
    }

    #[test]
    fn with_else_clause() {
        let source = "if {$cmd eq \"GET\"} {\n    handle_get\n} elseif {$cmd eq \"POST\"} {\n    handle_post\n} else {\n    handle_other\n}";
        let r = run(source, 0).expect("result");
        assert!(r.apply(source).contains("default"));
    }

    #[test]
    fn dynamic_rhs_pattern_returns_none() {
        // `$x eq $y` — the RHS `$y` can't be a literal braced
        // switch pattern (it would never match), so decline the conversion.
        let source = "if {$x eq $y} {\n    puts \"a\"\n} elseif {$x eq $z} {\n    puts \"b\"\n}";
        assert!(run(source, 0).is_none());
        // A `[cmd]` RHS is equally unusable as a literal pattern.
        let source2 =
            "if {$x eq [f]} {\n    puts \"a\"\n} elseif {$x eq \"b\"} {\n    puts \"b\"\n}";
        assert!(run(source2, 0).is_none());
        // FP-guard: literal string RHS values still convert.
        let source3 =
            "if {$x eq \"a\"} {\n    puts \"a\"\n} elseif {$x eq \"b\"} {\n    puts \"b\"\n}";
        assert!(run(source3, 0).is_some());
    }

    #[test]
    fn different_vars_returns_none() {
        let source =
            "if {$x eq \"a\"} {\n    puts \"x\"\n} elseif {$y eq \"b\"} {\n    puts \"y\"\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn single_branch_returns_none() {
        assert!(run("if {$x eq \"a\"} { puts \"alpha\" }", 0).is_none());
    }

    #[test]
    fn ne_operator_returns_none() {
        let source = "if {$x ne \"a\"} {\n    puts \"not a\"\n} elseif {$x ne \"b\"} {\n    puts \"not b\"\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn rewrite_covers_entire_if_command() {
        let source = "if {$x eq \"a\"} {\n    puts 1\n} elseif {$x eq \"b\"} {\n    puts 2\n}";
        let applied = run(source, 0).expect("result").apply(source);
        assert_eq!(
            applied,
            "switch -exact -- $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}"
        );
        let trimmed = applied.trim();
        assert!(trimmed.ends_with('}'));
        assert!(!trimmed.ends_with("}}"), "{trimmed:?}");
    }

    #[test]
    fn values_with_spaces_are_braced() {
        let source =
            "if {$x eq \"a b\"} {\n    puts one\n} elseif {$x eq \"c d\"} {\n    puts two\n}";
        let applied = run(source, 0).expect("result").apply(source);
        assert!(applied.contains("{a b}"), "{applied:?}");
        assert!(applied.contains("{c d}"), "{applied:?}");
    }

    #[test]
    fn inside_proc_body() {
        let source = "proc handler {method} {\n    if {$method eq \"GET\"} {\n        handle_get\n    } elseif {$method eq \"POST\"} {\n        handle_post\n    } elseif {$method eq \"PUT\"} {\n        handle_put\n    }\n}";
        // Cursor at line 1, col 4 — inside the `if`.
        let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
        let r = run(source, cursor).expect("nested result");
        assert!(r.title.to_lowercase().contains("switch"));
    }

    /// The same conversion must fire inside an `apply` lambda
    /// body.  `apply`'s literal is `ArgRole::LambdaLiteral`, so
    /// `find_command_at` has to split it and descend into element 1;
    /// reading the `{m}` argument list as a command name finds no `if` at
    /// all, silently disabling this and the four other
    /// `body_words`-backed code actions there.
    #[test]
    fn inside_apply_lambda_body() {
        let source = "proc handler {} {\n    apply {{m} {\n        if {$m eq \"GET\"} {\n            handle_get\n        } elseif {$m eq \"POST\"} {\n            handle_post\n        } elseif {$m eq \"PUT\"} {\n            handle_put\n        }\n    }} $x\n}\n";
        let cursor = u32::try_from(source.find("if {$m").unwrap()).unwrap();
        let r = run(source, cursor).expect("result inside the apply lambda");
        assert!(r.title.to_lowercase().contains("switch"));
        let applied = r.apply(source);
        assert!(applied.contains("switch -exact -- $m"), "{applied:?}");
        // The rewrite lands inside the lambda body, leaving `apply`'s own
        // argument list and the enclosing proc intact.
        assert!(applied.contains("apply {{m} {"), "{applied:?}");
        assert!(applied.starts_with("proc handler {} {\n"), "{applied:?}");
    }

    /// This refactor walks whatever clause plan the registry resolves for
    /// `if` — never a hardcoded Rust-side `if`/`elseif`/`else` keyword
    /// table — so a pack overlay that redeclares `if`'s own grammar (a
    /// registry fact a `.tclspec` pack states exactly the same way) is
    /// still read correctly. Negative: a pack overlay for `if` with no
    /// clause grammar at all has nothing for `clause_plan` to walk, so the
    /// conversion declines rather than guessing.
    #[test]
    fn if_to_switch_reads_the_clause_plan() {
        use tcl_registry::{
            Arity, ClauseGrammarSpec, ClauseRow, ClauseSelection, ClauseSlot, ClauseTiming,
            CommandSpec,
        };

        const COND_CLAUSE: &[ClauseSlot] =
            &[ClauseSlot::of(ArgRole::Expr), ClauseSlot::of(ArgRole::Body)];
        // Deliberately not the shipped grammar's shape (no `then` noise
        // word, no `else` tail) — a pack's own if-shaped grammar, not a
        // copy of `if`'s real one.
        const PACK_GRAMMAR: ClauseGrammarSpec = ClauseGrammarSpec {
            head: ClauseRow::head(COND_CLAUSE, ClauseTiming::Selected),
            rows: &[ClauseRow::repeated(
                "elseif",
                COND_CLAUSE,
                ClauseTiming::Selected,
            )],
            tail: None,
            fallthrough_body: None,
            default_clause: None,
            selection: ClauseSelection::FirstMatch,
            surface: None,
        };

        let source = "if {$x eq \"a\"} {\n    puts \"alpha\"\n} elseif {$x eq \"b\"} {\n    puts \"beta\"\n}";
        let li = LineIndex::new(source);

        let mut with_grammar = super::super::test_registry();
        with_grammar.insert(CommandSpec {
            name: "if",
            arity: Arity::at_least(2),
            arg_role_resolver_roles: &[ArgRole::Expr, ArgRole::Body],
            clause_grammar: Some(&PACK_GRAMMAR),
            ..CommandSpec::DEFAULT
        });
        let r = if_to_switch(source, 0, &with_grammar, &li, LexerConfig::default());
        assert!(
            r.is_some(),
            "a pack-declared if-shaped grammar still converts"
        );

        let mut without_grammar = super::super::test_registry();
        without_grammar.insert(CommandSpec {
            name: "if",
            arity: Arity::at_least(2),
            clause_grammar: None,
            ..CommandSpec::DEFAULT
        });
        assert!(
            if_to_switch(source, 0, &without_grammar, &li, LexerConfig::default()).is_none(),
            "a command without a clause grammar is never converted"
        );
    }

    /// The variable word must be one whole reference: `$x}` reads `x` then
    /// the text `}`, and `${x}y` reads `x` then `y` (tclsh 8.4.20–9.1.0).
    #[test]
    fn variable_word_is_one_whole_reference() {
        let config = LexerConfig::default();
        assert_eq!(parse_var_word("$x", config).as_deref(), Some("x"));
        assert_eq!(parse_var_word("\"${x}\"", config).as_deref(), Some("x"));
        assert_eq!(parse_var_word("$x}", config), None);
        assert_eq!(parse_var_word("${x}y", config), None);
    }
}
