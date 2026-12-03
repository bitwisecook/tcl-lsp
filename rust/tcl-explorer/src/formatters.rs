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

//! Display/serialisation helpers shared by the explorer views.
//!
//! `preview`, `range_dict`, and the IR statement `stmt_kind` /
//! `stmt_summary` / `stmt_color_class` projections. These are the single
//! source of truth for both the JSON serialiser and the text/TUI
//! renderers.

use serde_json::{Value, json};

use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::interprocedural::{ConstantReturn, ProcSummary};
use tcl_compiler::optimiser::helpers::literals::format_constant;
use tcl_compiler::shimmer::type_name;
use tcl_compiler::taint::{TaintColour, TaintLattice};
use tcl_compiler::types::{TypeKind, TypeLattice};
use tcl_lexer::{ByteCol, LineIndex, SourcePosition, Span};
use tcl_registry::value_transfer::NumericValue;
use tcl_syntax::expr::ast::render_expr;
use tcl_values::lattice::{ConstValue, LatticeValue};

/// Escape and truncate text for display.
///
/// Escapes `\`, newline, and tab, then truncates on the *escaped* string's
/// character length: `escaped[:limit-3] + "..."` when longer than `limit`.
#[must_use]
pub fn preview(text: &str, limit: usize) -> String {
    let escaped: String = text
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    let len = escaped.chars().count();
    if len > limit {
        let head: String = escaped.chars().take(limit.saturating_sub(3)).collect();
        format!("{head}...")
    } else {
        escaped
    }
}

/// The inclusive end offset of `span`, widened to cover a braced/quoted/
/// bracketed closer when one immediately follows, operating on a
/// `[start, end)` span.
///
/// A `Span` is `[start, end)` (exclusive), so its inclusive last byte is
/// `end - 1`. Whether a delimited word's closer sits past that is the
/// [`tcl_lexer::word_span_at`] family's question, not the explorer's: an
/// empty `{}` / `[]` / `""` already ends *on* its closer and must never be
/// widened, while a word whose last inner byte happens to be a closer
/// (`{$x eq {}}`) still needs widening. This is the single shared
/// implementation of that arithmetic, rather than re-deriving it at each
/// call site.
fn widened_inclusive_end(span: Span, source: &str) -> u32 {
    tcl_lexer::word_span_at(source, span)
        .end()
        .saturating_sub(1)
}

/// Convert a [`Span`] to the explorer's range dict.
///
/// `endCol` / `endOffset` are the inclusive end plus one (the front-end
/// slices with an exclusive end), computed from the *inclusive* end
/// position so a closer on the next line does not roll the column over.
///
/// `startCol` / `endCol` / `startOffset` / `endOffset` count **bytes** —
/// [`LineIndex::position_at`] returns a [`tcl_lexer::ByteCol`], which agrees
/// with an editor column only for ASCII. The web front-end slices the source
/// string it was handed, so bytes are what it wants; an editor host placing a
/// caret does not, because both `VS Code` positions and `IntelliJ` document
/// offsets are UTF-16. `startColUtf16` / `endColUtf16` carry the same two
/// positions in UTF-16 code units so a host never has to re-derive them (the
/// line numbers are encoding-independent and are shared).
#[must_use]
pub fn range_dict(span: Span, line_index: &LineIndex, source: &str) -> Value {
    let start = line_index.position_at(span.start());
    let inclusive_end = widened_inclusive_end(span, source);
    let end = line_index.position_at(inclusive_end);
    let start_utf16 = line_index.position_at_utf16(span.start(), source);
    let end_utf16 = line_index.position_at_utf16(inclusive_end, source);
    // `inclusive_end` is the last *byte* of the final character, so
    // `position_at_utf16` snaps back to that character's start. Advancing by
    // one code unit would land inside a surrogate pair for anything outside
    // the BMP — an emoji is two units — and hand both editor hosts a range
    // ending mid-character. Advance by the character's own width instead.
    // Deriving this from the exclusive byte end directly is not equivalent:
    // that offset can be the first column of the *next* line, which is why
    // the inclusive end is what the line number comes from.
    let exclusive_end = tcl_lexer::word_span_at(source, span).end() as usize;
    let end_units = source
        .get(..exclusive_end)
        .and_then(|s| s.chars().next_back())
        .and_then(|c| u32::try_from(c.len_utf16()).ok())
        .unwrap_or(1);
    let mut range = byte_range_json(
        start,
        SourcePosition::new(
            end.line,
            ByteCol::new(end.character.get() + 1),
            end.offset + 1,
        ),
    );
    range["startColUtf16"] = json!(start_utf16.character.get());
    range["endColUtf16"] = json!(end_utf16.character.get() + end_units);
    range
}

/// Serialise a zero-based byte range with an exclusive end. Callers choose
/// the geometry first, including whether a highlight needs its closer.
#[must_use]
pub fn byte_range_json(start: SourcePosition, end: SourcePosition) -> Value {
    json!({
        "startLine": start.line,
        "startCol": start.character.get(),
        "startOffset": start.offset,
        "endLine": end.line,
        "endCol": end.character.get(),
        "endOffset": end.offset,
    })
}

/// Short name for an IR statement kind.
///
/// The returned `IR*` strings are the explorer's stable wire labels for
/// [`Statement`] variants, not Rust type names; the JSON schema, the
/// snapshot fixtures, and the web UI all key off them.
#[must_use]
pub fn stmt_kind(stmt: &Statement) -> &'static str {
    match stmt {
        Statement::AssignConst { .. } => "IRAssignConst",
        Statement::AssignExpr { .. } => "IRAssignExpr",
        Statement::AssignValue { .. } => "IRAssignValue",
        Statement::Incr { .. } => "IRIncr",
        Statement::ExprEval { .. } => "IRExprEval",
        Statement::Call { .. } => "IRCall",
        Statement::NativeCall { .. } => "IRNativeCall",
        Statement::Return { .. } => "IRReturn",
        Statement::Barrier { .. } => "IRBarrier",
        Statement::Block { .. } => "IRBlock",
        Statement::UpFrame { .. } => "IRUpFrame",
        Statement::If { .. } => "IRIf",
        Statement::For { .. } => "IRFor",
        Statement::While { .. } => "IRWhile",
        Statement::Foreach { .. } => "IRForeach",
        Statement::Catch { .. } => "IRCatch",
        Statement::Try { .. } => "IRTry",
        Statement::Switch { .. } => "IRSwitch",
    }
}

/// CSS class for an IR statement kind.
#[must_use]
pub fn stmt_color_class(stmt: &Statement) -> &'static str {
    match stmt {
        Statement::Barrier { .. } => "ir-barrier",
        Statement::Call { .. } => "ir-call",
        Statement::AssignConst { .. }
        | Statement::AssignExpr { .. }
        | Statement::AssignValue { .. }
        | Statement::Incr { .. } => "ir-assign",
        Statement::Return { .. } => "ir-return",
        Statement::If { .. } | Statement::For { .. } | Statement::Switch { .. } => "ir-control",
        _ => "ir-other",
    }
}

/// One-line summary of an IR statement.
///
/// The single source of truth for both the text renderers and the JSON
/// serialiser. Statement kinds without an explicit case fall through to
/// the statement's type name by default.
#[must_use]
pub fn stmt_summary(stmt: &Statement) -> String {
    match stmt {
        Statement::AssignConst { name, value, .. } => {
            format!("assign-const {name} = {value}")
        }
        Statement::AssignExpr { name, expr, .. } => {
            format!(
                "assign-expr {name} = [expr {{{}}}]",
                preview(&render_expr(expr), 48)
            )
        }
        Statement::AssignValue { name, value, .. } => {
            format!("assign-value {name} = {}", preview(value, 48))
        }
        Statement::Incr { name, amount, .. } => match amount {
            Some(a) => format!("incr {name} {}", preview(a, 32)),
            None => format!("incr {name}"),
        },
        Statement::Call { command, args, .. } => {
            let mut rendered = args
                .iter()
                .take(4)
                .map(|a| preview(a, 20))
                .collect::<Vec<_>>()
                .join(" ");
            if args.len() > 4 {
                rendered.push_str(" ...");
            }
            if rendered.is_empty() {
                format!("call {command}")
            } else {
                format!("call {command} {rendered}")
            }
        }
        Statement::Return { value, .. } => match value {
            Some(v) => format!("return {}", preview(v, 48)),
            None => "return".to_owned(),
        },
        Statement::Barrier {
            reason, command, ..
        } => {
            if command.is_empty() {
                format!("barrier {reason}")
            } else {
                format!("barrier {reason} ({command})")
            }
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            let els = if else_body.is_some() { ", else" } else { "" };
            format!("if ({} clause(s){els})", clauses.len())
        }
        Statement::For { condition, .. } => {
            format!("for ({})", preview(&render_expr(condition), 40))
        }
        Statement::Switch { subject, arms, .. } => {
            format!("switch {} ({} arm(s))", preview(subject, 40), arms.len())
        }
        // ExprEval / Block / UpFrame / While / Foreach / Catch / Try fall
        // through to the class name, using the default.
        other => stmt_kind(other).to_owned(),
    }
}

/// Renders a constant string the way `repr()` would — the form
/// `format_return_shape` embeds. Chooses the quote accordingly (double
/// quotes when the string has a `'` but no `"`, else single) and escapes
/// backslash, the chosen quote, and the common control chars.
pub(crate) fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// A constant return as the fold spells it ([`ConstantReturn::text`]), text
/// quoted `repr()`-style.
fn constant_return_text(c: &ConstantReturn) -> String {
    let (kind, text) = c.as_kind_text();
    if kind == "str" {
        py_repr_str(&text)
    } else {
        text
    }
}

/// Project a [`ProcSummary`]'s return facts to a display string.
#[must_use]
pub fn format_return_shape(s: &ProcSummary) -> String {
    if s.returns_constant {
        let r = s
            .constant_return
            .as_ref()
            .map_or_else(|| "None".to_owned(), constant_return_text);
        return format!("const({r})");
    }
    if let Some(param) = &s.return_passthrough_param {
        return format!("passthrough({param})");
    }
    if !s.return_depends_on_params.is_empty() {
        return format!("depends({})", s.return_depends_on_params.join(","));
    }
    "unknown".to_owned()
}

/// Project a type lattice to its display string.
#[must_use]
pub fn format_type(tl: &TypeLattice) -> String {
    match tl.kind() {
        TypeKind::Unknown => "?".to_owned(),
        TypeKind::Overdefined => "*".to_owned(),
        // A container with tracked element facts renders them
        // (`List<Numeric, ?>` / `Dict<OBJECT(C)*>`); scalar shapes and
        // fact-free containers keep the bare lowercase name.
        TypeKind::Known => match tl.single_shape() {
            Some(shape)
                if !matches!(
                    tl.elements(),
                    None | Some(tcl_compiler::types::Elements::Unknown)
                ) =>
            {
                shape.to_string()
            }
            _ => tl.tcl_type().map_or_else(|| "?".to_owned(), type_name),
        },
        // A multi-member union renders every member (`shimmered(a/b)`,
        // `shimmered(a/b/c)` for the 3+-way merges the union lattice now
        // tracks instead of collapsing to overdefined).
        TypeKind::Shimmered => {
            let names: Vec<String> = tl.shapes().iter().map(|s| type_name(s.coarse())).collect();
            format!("shimmered({})", names.join("/"))
        }
    }
}

/// The lattice-kind name, lowercased (`unknown` / `known` / `shimmered` /
/// `overdefined`) — `tl.kind.name.lower()`.
#[must_use]
pub fn type_kind_name(kind: TypeKind) -> String {
    format!("{kind:?}").to_ascii_lowercase()
}

/// Project a taint lattice to its display string: `untainted`, `tainted`, or
/// `tainted(<colours>)` with the non-`TAINTED` colour names lowercased in
/// declaration order.
#[must_use]
pub fn format_taint(tl: &TaintLattice) -> String {
    if !tl.colours.contains(TaintColour::TAINTED) {
        return "untainted".to_owned();
    }
    let colours: Vec<String> = tl
        .colours
        .iter_names()
        .filter(|(name, _)| *name != "TAINTED")
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect();
    if colours.is_empty() {
        "tainted".to_owned()
    } else {
        format!("tainted({})", colours.join(","))
    }
}

/// A single SCCP constant as the fold spells it (`1` for a true boolean,
/// `1e+301` for a double), text quoted `repr()`-style, so it reads as
/// [`format_return_shape`] reads the same value.
fn const_value_repr(c: &ConstValue) -> String {
    match c {
        ConstValue::String(s) => py_repr_str(s.as_str()),
        // No release is selected here, so the fold has no proved spelling for
        // a double; the view shows the one a constant return shows.
        ConstValue::Number(NumericValue::Float(value)) => {
            format_constant(c).unwrap_or_else(|| ConstantReturn::float(*value).text())
        }
        ConstValue::Number(_) => format_constant(c).unwrap_or_default(),
    }
}

/// Project an SCCP lattice value to its display string
/// (`unknown` / `overdefined` / `const(<repr>)`).
/// A `ConstSet` renders as `const(None)` because the constset's scalar
/// `value` field is `None`.
#[must_use]
pub fn format_lattice(value: &LatticeValue) -> String {
    match value {
        LatticeValue::Unknown => "unknown".to_owned(),
        LatticeValue::Overdefined => "overdefined".to_owned(),
        LatticeValue::Const(c) => format!("const({})", const_value_repr(c)),
        LatticeValue::ConstSet(_) => "const(None)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclusive_end_widens_a_delimited_word_to_its_closer() {
        // `{a b}` — the lexer's span stops on the last inner byte, so the
        // explorer's inclusive end must advance onto the `}`.
        assert_eq!(widened_inclusive_end(Span::new(0, 4), "{a b}"), 4);
        assert_eq!(widened_inclusive_end(Span::new(0, 2), "[x]"), 2);
        assert_eq!(widened_inclusive_end(Span::new(0, 3), "\"ab\""), 3);
    }

    #[test]
    fn inclusive_end_does_not_overshoot_an_empty_pair() {
        // `a {}}` — the empty `{}`'s span already ends on its own closer;
        // widening it would report the *enclosing* body's `}`.
        assert_eq!(widened_inclusive_end(Span::new(2, 4), "a {}}"), 3);
    }

    #[test]
    fn inclusive_end_widens_a_word_ending_in_a_nested_empty_pair() {
        // `{$x eq {}}` already ends in a `}` — the inner
        // pair's — and still needs its own closer.
        let source = "while {$x eq {}} {}";
        assert_eq!(widened_inclusive_end(Span::new(6, 15), source), 15);
        assert_eq!(source.as_bytes()[15], b'}');
    }

    #[test]
    fn inclusive_end_widens_a_braced_variable_word() {
        // `${x}` — the `Var` token span excludes the closing `}`, so without
        // widening the explorer would report a range one byte short of the
        // word.
        assert_eq!(widened_inclusive_end(Span::new(0, 3), "${x}"), 3);
        // `${}` is the degenerate empty name: already whole.
        assert_eq!(widened_inclusive_end(Span::new(0, 3), "${}}"), 2);
    }

    #[test]
    fn inclusive_end_leaves_undelimited_and_unterminated_spans_alone() {
        assert_eq!(widened_inclusive_end(Span::new(0, 5), "plain"), 4);
        assert_eq!(widened_inclusive_end(Span::new(0, 2), "{a"), 1);
        assert_eq!(widened_inclusive_end(Span::new(0, 0), ""), 0);
    }

    #[test]
    fn range_dict_reports_the_exclusive_end_past_the_closer() {
        let source = "{a b}";
        let li = LineIndex::new(source);
        let d = range_dict(Span::new(0, 4), &li, source);
        assert_eq!(d["startOffset"], 0);
        assert_eq!(d["endOffset"], 5);
        assert_eq!(d["endCol"], 5);
    }

    /// The byte columns are what the web front-end slices with; the UTF-16
    /// pair is what an editor host places a caret with. They agree on ASCII
    /// and must not on anything else, or a host would be placing carets in
    /// the wrong column for every non-ASCII line.
    #[test]
    fn range_dict_carries_utf16_columns_beside_the_byte_ones() {
        let ascii = "set a 1";
        let li = LineIndex::new(ascii);
        let d = range_dict(Span::new(4, 5), &li, ascii);
        assert_eq!(d["startCol"], d["startColUtf16"]);
        assert_eq!(d["endCol"], d["endColUtf16"]);

        // `é` is two UTF-8 bytes and one UTF-16 code unit, so every column
        // after it disagrees by one.
        let source = "set é 1";
        let li = LineIndex::new(source);
        let value = u32::try_from(source.find('1').unwrap()).unwrap();
        let d = range_dict(Span::new(value, value + 1), &li, source);
        assert_eq!(d["startCol"], 7, "byte column counts é as two");
        assert_eq!(d["startColUtf16"], 6, "UTF-16 column counts é as one");
        assert_eq!(d["endCol"], 8);
        assert_eq!(d["endColUtf16"], 7);
        assert_eq!(d["startLine"], 0, "line numbers are encoding-independent");
    }

    #[test]
    fn range_dict_spans_the_whole_of_a_surrogate_pair() {
        // An emoji is four UTF-8 bytes and *two* UTF-16 code units. The
        // inclusive end lands on its last byte, which maps back to the
        // character's start, so an end column derived by adding a single unit
        // would stop between the two halves of the pair and leave both editor
        // hosts selecting half a character.
        let source = "set v 😀";
        let li = LineIndex::new(source);
        let start = u32::try_from(source.find('😀').unwrap()).unwrap();
        let d = range_dict(Span::new(start, start + 4), &li, source);
        assert_eq!(d["startColUtf16"], 6, "the emoji starts after `set v `");
        assert_eq!(
            d["endColUtf16"], 8,
            "the end must clear both code units of the pair",
        );
    }

    #[test]
    fn a_constant_return_is_spelled_as_the_fold_spells_it() {
        for (constant, shape) in [
            (ConstantReturn::int(7), "const(7)"),
            (ConstantReturn::float(1.0), "const(1.0)"),
            (ConstantReturn::float(1e301), "const(1e+301)"),
            (ConstantReturn::boolean(true), "const(true)"),
            (ConstantReturn::string("a b".to_owned()), "const('a b')"),
        ] {
            let summary = ProcSummary {
                returns_constant: true,
                constant_return: Some(constant),
                ..ProcSummary::unknown("::p")
            };
            assert_eq!(format_return_shape(&summary), shape);
        }
    }

    #[test]
    fn a_lattice_constant_is_spelled_as_the_fold_spells_it() {
        for (constant, shape) in [
            (ConstValue::int(7), "const(7)"),
            (ConstValue::float(1.0), "const(1.0)"),
            (ConstValue::float(1e301), "const(1e+301)"),
            (ConstValue::float(f64::INFINITY), "const(Inf)"),
            (ConstValue::boolean(true), "const(1)"),
            (ConstValue::boolean(false), "const(0)"),
            (ConstValue::String("a b".into()), "const('a b')"),
        ] {
            assert_eq!(format_lattice(&LatticeValue::Const(constant)), shape);
        }
    }
}
