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

//! Inline variable — replace a single-use variable with its value.

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::types::{Scope, VarDef};
use tcl_compiler::const_subst::ConstSubstCtx;
use tcl_compiler::realm::document_realm_bindings_with_config;
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_lexer::{LexerConfig, LineIndex, Token, TokenType};
use tcl_registry::CommandRegistry;
use tcl_registry::hooks::LoweringHookId;

use super::frame_use::{Frame, Surroundings};
use super::{
    MAX_COMMAND_SEARCH_DEPTH, RefactorEdit, Refactoring, find_command_at, token_end_offset,
};
use crate::code_actions::ActionKind;

/// Inline the variable defined by the `set` command at byte offset
/// `cursor`.
///
/// Only inlines when the cursor is on a `set var value` command and the
/// variable has exactly one reference after the definition; returns
/// `None` otherwise.
#[must_use]
pub fn inline_variable(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    line_index: &LineIndex,
) -> Option<Refactoring> {
    // The document's own lexing grammar — `analysis.dialect` carries the
    // name the host analysed this document under (issue: dialect-drift).
    let config =
        LexerConfig::from_grammar(crate::environment_for_dialect(&analysis.dialect).grammar());
    let cmd = find_command_at(
        source,
        cursor,
        Some(LoweringHookId::Set.as_str()),
        registry,
        config,
    )?;
    if cmd.texts.len() != 3
        || registry.get(cmd.name())?.lowering_hook != Some(LoweringHookId::Set)
        || cmd.expand_word.is_some()
        || cmd.is_partial
    {
        return None;
    }
    let var_name = cmd.texts[1].clone();

    // The value word, verbatim from source (widened to include any
    // closing quote / brace / bracket).
    let value_tok = cmd.argv[2];
    let value_span = tcl_lexer::word_span_at(source, value_tok.span);
    let value_text = source.get(value_span.as_range())?;
    if !value_can_move(source, &cmd, value_text, registry, config) {
        return None;
    }

    // Locate the var definition whose defining line matches the `set`
    // command's line.
    let cmd_line = line_index.line_at(cmd.span.start());
    let var_def = walk_scopes(&analysis.global_scope).into_iter().find(|vd| {
        vd.name == var_name && line_index.line_at(vd.definition_span.start()) == cmd_line
    })?;

    // Only inline when used exactly once.
    if var_def.references.len() != 1 {
        return None;
    }
    let ref_span = var_def.references[0];
    if ref_span.start() < cmd.execution_span(source).end() {
        return None;
    }

    let set_span = super::command_span_offsets(source, &cmd);
    if is_reached_by_name(source, set_span, &var_name, analysis, registry) {
        return None;
    }

    let delete = set_deletion(source, set_span)?;

    // Resolve the reference's VAR token + enclosing word so we know,
    // from the tokens alone, whether the reference is a standalone word
    // or interpolated inside a larger word.
    let ctx = reference_token(source, ref_span.start(), registry, config)?;

    // The `$var` / `${var}` span to replace.  The VAR token starts at
    // `$`; its end omits the braced form's `}`, so re-add it.
    let ref_start = ctx.var_tok.span.start();
    let mut ref_end = token_end_offset(source, ctx.var_tok);
    if source
        .get(ref_start as usize..ref_start as usize + 2)
        .is_some_and(|s| s == "${")
        && source.as_bytes().get(ref_end as usize) == Some(&b'}')
    {
        ref_end += 1;
    }

    // A standalone word keeps the value verbatim (preserving quotes /
    // braces so it stays one word).  Interpolated inside a larger word,
    // splice the unquoted content instead — keeping the delimiters would
    // yield `"hello "world""`.  A bare (unquoted) concatenation can only
    // take a value with no whitespace.
    let new_text = if ctx.word_is_single {
        value_text.to_owned()
    } else {
        let inner = dequote(value_text);
        // Splicing a brace-quoted (literal) value into an interpolated context
        // (a bare concatenation or inside `"…"`) would ACTIVATE any `$`/`[`/`\`
        // that were literal inside the braces: `set x {a $b}` inlined into
        // `puts "v: $x"` must not turn `$b` into a live substitution.
        // Decline the refactor rather than change the value.
        let was_braced = value_text.trim_start().starts_with('{');
        if was_braced && inner.bytes().any(|b| matches!(b, b'$' | b'[' | b'\\')) {
            return None;
        }
        if ctx.var_tok.in_quote && inner.contains('"') {
            return None;
        }
        if !ctx.var_tok.in_quote
            && inner
                .chars()
                .any(|ch| ch.is_whitespace() || matches!(ch, ';' | ']' | '"' | '{' | '}'))
        {
            return None;
        }
        // The name before it would take the value in (`$a$x` as `$a1`).
        if ctx.follows_bare_name
            && inner.starts_with(|ch: char| ch.is_alphanumeric() || matches!(ch, '_' | ':' | '('))
        {
            return None;
        }
        inner.to_owned()
    };

    let replace = RefactorEdit {
        start: ref_start,
        end: ref_end,
        new_text,
    };

    Some(Refactoring {
        title: format!("Inline variable '${var_name}'"),
        edits: vec![delete, replace],
        kind: ActionKind::RefactorInline,
        data_group: None,
        disabled: None,
    })
}

/// Whether something besides `$name` can reach the variable `name` that the
/// command at `set_span` assigns, so that it has to exist.
fn is_reached_by_name(
    source: &str,
    set_span: (u32, u32),
    name: &str,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
) -> bool {
    let walk = super::FrameWalk::new(source, analysis);
    let frame = Frame::around(source, &walk, set_span.0);
    let around = Surroundings::of(source, &walk, registry, &frame, set_span);
    // A script like `after 1 {…}` borrows the frame of other code.
    frame.borrowed
        || around.unnamed
        || around.shifted.contains(name)
        || around.shared.contains(name)
        || around.linked.contains(name)
        // `upvar 1 x y` in a procedure of this document.
        || analysis
            .all_procs
            .values()
            .any(|proc_def| proc_def.caller_frame_literals.contains_key(name))
}

/// The edit that deletes the `set` command at `set_span`, and with it the
/// whole line when the command is alone on one: the leading indentation
/// belongs to the deleted line, so leaving it behind would push the following
/// line out by that much.
fn set_deletion(source: &str, set_span: (u32, u32)) -> Option<RefactorEdit> {
    let (mut start, mut end) = set_span;
    let line_start = source[..start as usize].rfind('\n').map_or(0, |nl| nl + 1);
    if source.get(line_start..start as usize)?.trim().is_empty() {
        start = u32::try_from(line_start).ok()?;
    }
    if source.as_bytes().get(end as usize) == Some(&b'\n') {
        end += 1;
    }
    Some(RefactorEdit {
        start,
        end,
        new_text: String::new(),
    })
}

/// Allow literal values and command substitutions the registry can prove
/// constant without consulting the local variables or the call frame.
fn value_can_move(
    source: &str,
    definition: &SegmentedCommand,
    value: &str,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> bool {
    let fragments = &definition.word_fragments[2];
    if fragments
        .iter()
        .all(|fragment| matches!(fragment.token.kind, TokenType::Str | TokenType::Esc))
    {
        return true;
    }
    let [fragment] = fragments.as_slice() else {
        return false;
    };
    if fragment.token.kind != TokenType::Cmd {
        return false;
    }
    let Some(interior) = value
        .strip_prefix('[')
        .and_then(|word| word.strip_suffix(']'))
    else {
        return false;
    };
    let bindings = document_realm_bindings_with_config(source, config, registry);
    if !bindings.is_empty() {
        return false;
    }
    ConstSubstCtx {
        registry,
        resolution_namespace: "::",
        version: registry
            .profile()
            .and_then(tcl_dialect::DialectProfile::const_fold_version),
        defining_class: None,
        trusts: &|_| true,
        lookup_var: &|_| None,
        availability: None,
        source_encoding: config.source.declared(),
    }
    .fold_cmd_subst(interior)
    .is_some()
}

/// Resolved reference context — the VAR token, whether it is its own
/// word.
struct RefContext {
    var_tok: Token,
    word_is_single: bool,
    /// Whether a `$name` written without braces ends where the token starts.
    follows_bare_name: bool,
}

/// Resolve `ref_off` through the segmenter
/// to its VAR token and enclosing word.
fn reference_token(
    source: &str,
    ref_off: u32,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<RefContext> {
    let cmd = find_command_at(source, ref_off, None, registry, config)?;
    resolve_in_command(source, &cmd, ref_off, config, 0)
}

/// Resolve `ref_off` against `cmd`'s own tokens, descending into the
/// command substitution that holds it when it is not one of them.
///
/// `set r [f $x]` reaches `$x` only through the `[f $x]` word, and it is
/// the *inner* command's words that decide how the value may be spliced:
/// `$x` is a whole word of `f`, so the value keeps its own quoting.
fn resolve_in_command(
    source: &str,
    cmd: &SegmentedCommand,
    ref_off: u32,
    config: LexerConfig,
    depth: u32,
) -> Option<RefContext> {
    // An array index has no token of its own, so `$x` in `$a($x)` finds none.
    let var_tok = cmd
        .all_tokens
        .iter()
        .copied()
        .find(|tok| tok.kind == TokenType::Var && tok.span.start() == ref_off);
    let follows_bare_name = cmd
        .all_tokens
        .iter()
        .any(|tok| tok.kind == TokenType::Var && tok.span.end() == ref_off);

    let Some(var_tok) = var_tok else {
        if MAX_COMMAND_SEARCH_DEPTH.exceeded(depth) {
            return None;
        }
        let (start, end) = substitution_interior(cmd, ref_off)?;
        let interior = source.get(start as usize..end as usize)?;
        let inner = segment_commands_with_offset_and_config(interior, start, config)
            .into_iter()
            .find(|c| c.span.start() <= ref_off && ref_off <= c.span.end())?;
        return resolve_in_command(source, &inner, ref_off, config, depth + 1);
    };

    for (word_tok, &is_single) in cmd.argv.iter().zip(cmd.single_token_word.iter()) {
        let word_start = word_tok.span.start();
        let word_end = token_end_offset(source, *word_tok);
        if word_start <= var_tok.span.start() && var_tok.span.start() < word_end {
            return Some(RefContext {
                var_tok,
                word_is_single: is_single && !var_tok.in_quote,
                follows_bare_name,
            });
        }
    }
    Some(RefContext {
        var_tok,
        word_is_single: !var_tok.in_quote,
        follows_bare_name,
    })
}

/// Byte range of the interior (brackets excluded) of `cmd`'s command
/// substitution containing `ref_off`.
fn substitution_interior(cmd: &SegmentedCommand, ref_off: u32) -> Option<(u32, u32)> {
    cmd.all_tokens
        .iter()
        .filter(|tok| tok.kind == TokenType::Cmd)
        .map(|tok| {
            (
                tok.span.start() + u32::from(tok.content_offset),
                tok.span.end(),
            )
        })
        .find(|&(start, end)| start <= ref_off && ref_off < end)
}

/// Strip one layer of matching `"…"` or `{…}` delimiters.
fn dequote(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        if bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
            return &value[1..value.len() - 1];
        }
        if bytes[0] == b'{' && bytes[bytes.len() - 1] == b'}' {
            return &value[1..value.len() - 1];
        }
    }
    value
}

/// Yield every `VarDef` in `scope` and its descendants.
fn walk_scopes(scope: &Scope) -> Vec<&VarDef> {
    walk_scopes_at_depth(scope, 0)
}

fn walk_scopes_at_depth(scope: &Scope, depth: u32) -> Vec<&VarDef> {
    if crate::MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return Vec::new();
    }
    let mut out: Vec<&VarDef> = scope.variables.values().collect();
    for child in &scope.children {
        out.extend(walk_scopes_at_depth(child, depth + 1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    use tcl_compiler::analyser::Analyser;

    fn run(source: &str, cursor: u32) -> Option<String> {
        let reg = super::super::test_registry();
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let li = LineIndex::new(source);
        inline_variable(source, cursor, &analysis, &reg, &li).map(|r| r.apply(source))
    }

    /// Oracle (tclsh 8.6, 9.0): without the `set`, `f` and `bump` fail with
    /// `can't read "n": no such variable`.
    #[test]
    fn a_variable_that_is_used_without_a_dollar_stays() {
        for rest in [
            "proc f {} {\n    global n\n    puts $n\n}\nf\n",
            "proc f {} {\n    puts $::n\n}\nf\n",
            "proc bump {name} {\n    upvar 1 $name v\n    incr v\n}\nbump n\n",
        ] {
            let src = format!("set n 1\nputs $n\n{rest}");
            assert_eq!(run(&src, 0), None, "{rest}");
        }
        let src = "set n 1\nputs $n\nproc f {n} {\n    puts $n\n}\nf 2\n";
        assert_eq!(
            run(src, 0).as_deref(),
            Some("puts 1\nproc f {n} {\n    puts $n\n}\nf 2\n")
        );
    }

    /// `walk_scopes_at_depth` recurses once per nested namespace / proc
    /// scope, and `MAX_SCOPE_WALK_DEPTH` (`crate::lib`) is what stops that
    /// recursion from overflowing `cargo test`'s bare ~2 MiB per-test
    /// stack: unguarded, it goes over at around 100 levels. The assertion
    /// is that 80 levels return at all, not what they return.
    #[test]
    fn deeply_nested_namespaces_survive_scope_walk() {
        const DEPTH: usize = 80;
        let mut source = String::new();
        for i in 0..DEPTH {
            let _ = writeln!(source, "namespace eval ns{i} {{");
        }
        source.push_str("set x 1\nputs $x\n");
        for _ in 0..DEPTH {
            source.push_str("}\n");
        }
        let analysis = Analyser::new().analyse(&source, "tcl8.6").clone();
        let _ = walk_scopes(&analysis.global_scope);
    }

    #[test]
    fn inline_single_use() {
        let source = "set name \"hello\"\nputs $name";
        let applied = run(source, 0).expect("result");
        assert!(!applied.contains("set name"), "{applied:?}");
        assert!(applied.contains("\"hello\""), "{applied:?}");
    }

    #[test]
    fn inline_braced_reference() {
        let source = "set x 1\nputs ${x}";
        assert_eq!(run(source, 0).as_deref(), Some("puts 1"));
    }

    #[test]
    fn does_not_inline_braced_literal_with_subst_into_quotes() {
        // `set x {a $b}` holds the LITERAL `a $b`. Inlining it
        // into `"v: $x"` would turn `$b` into a live substitution, so the
        // refactor must decline rather than corrupt the value.
        let source = "set x {a $b}\nputs \"v: $x\"";
        assert_eq!(run(source, 0), None);
        // A `[cmd]` in a braced literal is equally unsafe.
        let source2 = "set x {a [cmd]}\nputs \"v: $x\"";
        assert_eq!(run(source2, 0), None);
        // FP-guard: a braced literal WITHOUT substitution chars still inlines.
        let source3 = "set x {a b}\nputs \"v: $x\"";
        assert_eq!(run(source3, 0).as_deref(), Some("puts \"v: a b\""));
    }

    #[test]
    fn inline_preserves_following_line_without_trailing_newline() {
        let source = "set x 1\nset y $x";
        assert_eq!(run(source, 0).as_deref(), Some("set y 1"));
    }

    #[test]
    fn inline_into_command_substitution() {
        // The only use sits inside `[…]`, so the reference resolves through
        // the substitution's own command.
        let source = "set timeout 30\nset result [http::geturl $url -timeout $timeout]";
        assert_eq!(
            run(source, 0).as_deref(),
            Some("set result [http::geturl $url -timeout 30]")
        );
    }

    #[test]
    fn inline_into_nested_command_substitution() {
        let source = "set n 2\nputs [format %d [string repeat x $n]]";
        assert_eq!(
            run(source, 0).as_deref(),
            Some("puts [format %d [string repeat x 2]]")
        );
    }

    #[test]
    fn no_inline_of_a_reference_inside_a_braced_word() {
        // `expr {$n + 1}` holds `$n` in a braced literal, which `expr`
        // substitutes itself; the segmenter has no VAR token there, so
        // there is no reference span to rewrite.
        let source = "set n 2\nputs [expr {$n + 1}]";
        assert_eq!(run(source, 0), None);
    }

    #[test]
    fn inline_keeps_the_following_line_indentation() {
        // Deleting the `set` line must take its indentation with it.
        let source = "proc p {} {\n    set timeout 30\n    puts $timeout\n}";
        assert_eq!(
            run(source, 16).as_deref(),
            Some("proc p {} {\n    puts 30\n}")
        );
    }

    #[test]
    fn no_inline_multiple_uses() {
        assert!(run("set x 42\nputs $x\nputs $x", 0).is_none());
    }

    /// The command word is a use, and so is an array index (#3606).
    #[test]
    fn a_command_word_or_an_array_index_is_a_use() {
        assert_eq!(run("set c puts\n$c hi", 0).as_deref(), Some("puts hi"));
        assert!(run("set o [C new]\n$o m\nputs $o", 0).is_none());
        assert!(run("set i k\nputs $a($i)\nputs $i", 0).is_none());
        assert!(run("set i k\nputs $a($i)", 0).is_none());
        assert!(run("set x k\nputs [subst {$x}]", 0).is_none());
        assert_eq!(run("set y -\nputs $x$y", 0).as_deref(), Some("puts $x-"));
        // `$x1` reads another variable.
        assert!(run("set y 1\nputs $x$y", 0).is_none());
        assert_eq!(
            run("set y 1\nputs ${x}$y", 0).as_deref(),
            Some("puts ${x}1")
        );
    }

    #[test]
    fn no_inline_read_form() {
        assert!(run("set x", 0).is_none());
        // `$x` outside the script is the same variable.
        assert!(run("after 1 {set x 1; puts $x}\nvwait x", 10).is_none());
        let helper = "set x 1\nh\nputs $x\nproc h {} {upvar 1 x y; set y 2}\n";
        assert!(run(helper, 0).is_none());
    }

    /// Oracle (tclsh 8.6, 9.0): each program prints what the middle line sets.
    #[test]
    fn no_inline_of_a_variable_that_is_set_without_being_named() {
        for middle in [
            "dict with d {}",
            "uplevel 0 {set t 2}",
            "h",
            "set $n 2",
            "lassign {2 3} $n u",
            "eval \"set $n 2\"",
            "upvar 0 $n b",
            "catch $s",
            "if 1 $s",
            "switch 1 [list 1 $s]",
        ] {
            let src = format!(
                "proc h {{}} {{uplevel 1 {{set t 2}}}}\n\
                 proc f {{n d s}} {{\n    set t 1\n    {middle}\n    puts $t\n}}\n\
                 f t {{t 2}} {{set t 2}}\n"
            );
            let at = u32::try_from(src.find("set t 1").unwrap()).unwrap();
            assert_eq!(run(&src, at), None, "{middle}");
        }
        let other = "proc f {d} {\n    set t 1\n    puts $t\n}\n\
                     proc g {n d} {\n    set $n 2\n    dict with d {}\n}\n";
        assert!(run(other, 17).is_some());
    }

    #[test]
    fn no_inline_non_set() {
        assert!(run("puts \"hello\"", 0).is_none());
    }
}
