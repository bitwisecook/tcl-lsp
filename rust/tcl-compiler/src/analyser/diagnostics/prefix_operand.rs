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

//! W234: a prefix operator whose operand is a string that is no number.

use std::ops::Range;

use tcl_core_types::DiagCode;
use tcl_syntax::number::{Number, ParseFlags};

use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::expr_ast::{BinOp, ExprNode, UnaryOp};

/// A prefix operator applied to one literal or one command substitution.
struct PrefixUse<'a> {
    op: UnaryOp,
    operand: &'a ExprNode,
    /// The word comparison whose left operand this is.
    comparison: Option<BinOp>,
}

impl Analyser {
    /// Report each prefix operator in the braced expression `tok` whose
    /// operand can't be a number or a boolean. Any other word is substituted
    /// before `expr` reads it, so its operands aren't the ones in the source.
    pub(in crate::analyser) fn emit_w234_prefix_operand(&mut self, tok: tcl_lexer::Token) {
        let start = tok.span.start() as usize;
        // A braced token's span ends before its closing brace.
        let Some(text) = self
            .source
            .get(start..tok.span.end() as usize)
            .and_then(|word| word.strip_prefix('{'))
        else {
            return;
        };
        if !text.contains(['!', '-', '+', '~']) && !text.contains(UnaryOp::WordNot.as_str()) {
            return;
        }
        let parsed = crate::parse_expr_for_profile(text, Some(self.profile));
        let mut uses = Vec::new();
        collect_prefix_uses(&parsed, None, &mut uses, 0);
        let content = start + 1;
        let found: Vec<Diagnostic> = uses
            .iter()
            .filter_map(|found| self.w234_diagnostic(found, text, content))
            .collect();
        self.result.diagnostics.extend(found);
    }

    fn w234_diagnostic(
        &self,
        found: &PrefixUse<'_>,
        text: &str,
        content: usize,
    ) -> Option<Diagnostic> {
        let (reason, operand) = match found.operand {
            ExprNode::String {
                text: literal,
                start,
                end,
            } => {
                let value = tcl_syntax::expr::fixed_string_operand(literal)?;
                if self.may_be_number_or_boolean(value) {
                    return None;
                }
                (
                    "a string that is not a number or a boolean".to_owned(),
                    *start as usize..*end as usize + 1,
                )
            }
            ExprNode::Command {
                text: call,
                start,
                end,
            } => {
                let at = u32::try_from(content + *start as usize).ok()?;
                let command = self.never_numeric_command(call, at)?;
                (
                    format!("the value of '{command}', which is never a number or a boolean"),
                    *start as usize..*end as usize + 1,
                )
            }
            _ => return None,
        };
        let op = found.op.as_str();
        let hint = found
            .comparison
            .filter(|_| found.op.yields_boolean())
            .map_or_else(String::new, |comparison| {
                format!(
                    " '{op}' applies before '{comparison}': to negate the comparison, \
                     write !(A {comparison} B)."
                )
            });
        let range = with_operator(text, op, operand);
        Some(Diagnostic::new(
            DiagCode::W234,
            tcl_lexer::Span::new(
                u32::try_from(content + range.start).ok()?,
                u32::try_from(content + range.end).ok()?,
            ),
            format!(
                "The operand of '{op}' is {reason}, so Tcl raises an error when this runs.{hint}"
            ),
            Severity::Warning,
        ))
    }

    /// Whether some release could read `value` as a number, or reads it as a
    /// boolean.
    fn may_be_number_or_boolean(&self, value: &str) -> bool {
        let value = value.trim();
        let number = |flags| {
            matches!(
                tcl_syntax::number::parse_whole_with(value, flags),
                Some(Number::Int(_) | Number::Big { .. } | Number::Double(_) | Number::Nan { .. })
            )
        };
        tcl_syntax::boolean::is_boolean_word(value)
            || is_hexadecimal_fraction(value)
            || number(ParseFlags::default())
            || tcl_syntax::number::Numbers::of_profile(Some(self.profile))
                .syntax()
                .is_some_and(|syntax| number(ParseFlags::for_syntax(syntax)))
    }

    /// The command of `call`, when the registry says that what it reads is
    /// never a number or a boolean. A setter form returns something else.
    fn never_numeric_command(&self, call: &str, at: u32) -> Option<String> {
        let (command, args) =
            crate::value_shapes::parse_command_substitution_with_config(call, self.lexer_config())?;
        let spec = self.registry.as_deref()?.get(&command)?;
        let is_option = |arg: &String| spec.options.iter().any(|option| option.name == arg);
        if !spec.traits.contains(tcl_registry::Traits::NEVER_NUMERIC)
            || !(spec.setter_constraints.is_empty() || args.iter().all(is_option))
        {
            return None;
        }
        let qualified = crate::naming::normalise_qualified_name(&command);
        let shadowed =
            crate::analyser::utils::proc_shadows_call(&self.result.all_procs, &qualified, at)
                || self
                    .head_identities
                    .head_words(&command, at)
                    .resolved
                    .is_empty();
        (!shadowed).then_some(command)
    }
}

/// Whether `value` has the shape of C's hexadecimal floating point, such as
/// `0x1.8p3`, which Tcl 8.4 reads through the C library's `strtod`.
fn is_hexadecimal_fraction(value: &str) -> bool {
    let digits = value.trim_start_matches(['+', '-']);
    digits
        // number-drift-ok: C's grammar, not Tcl's; it only keeps W234 silent.
        .strip_prefix("0x")
        // number-drift-ok: as above.
        .or_else(|| digits.strip_prefix("0X"))
        .is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_hexdigit() || c == '.')
                && rest
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || matches!(c, '.' | 'p' | 'P' | '+' | '-'))
        })
}

/// `operand` extended back over the parentheses before it to its operator.
fn with_operator(text: &str, op: &str, operand: Range<usize>) -> Range<usize> {
    let before = text
        .get(..operand.start)
        .unwrap_or_default()
        .trim_end_matches(|c: char| c == '(' || c.is_whitespace());
    if before.ends_with(op) {
        before.len() - op.len()..operand.end
    } else {
        operand
    }
}

/// Whether `op` is a comparison spelled as a word.
fn is_word_comparison(op: BinOp) -> bool {
    op.yields_boolean()
        && !matches!(op, BinOp::WordAnd | BinOp::WordOr)
        && op.as_str().starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Collect the prefix operators that run when the expression does. A literal
/// before `&&`, `||` or `?` may keep what follows from running.
fn collect_prefix_uses<'a>(
    node: &'a ExprNode,
    comparison: Option<BinOp>,
    found: &mut Vec<PrefixUse<'a>>,
    depth: u32,
) {
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    let constant =
        |node: &ExprNode| matches!(node, ExprNode::Literal { .. } | ExprNode::String { .. });
    match node {
        ExprNode::Unary { op, operand } => {
            found.push(PrefixUse {
                op: *op,
                operand,
                comparison,
            });
            collect_prefix_uses(operand, None, found, depth + 1);
        }
        ExprNode::Binary { op, left, right } => {
            let comparison = is_word_comparison(*op).then_some(*op);
            collect_prefix_uses(left, comparison, found, depth + 1);
            let lazy = matches!(op, BinOp::And | BinOp::Or | BinOp::WordAnd | BinOp::WordOr);
            if !(lazy && constant(left)) {
                collect_prefix_uses(right, None, found, depth + 1);
            }
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            collect_prefix_uses(condition, None, found, depth + 1);
            if !constant(condition) {
                collect_prefix_uses(true_branch, None, found, depth + 1);
                collect_prefix_uses(false_branch, None, found, depth + 1);
            }
        }
        ExprNode::Call { args, .. } => {
            for arg in args {
                collect_prefix_uses(arg, None, found, depth + 1);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::analyser::Analyser;

    const TCL: [&str; 5] = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];

    /// The marked text and the message of each W234, identical on the
    /// whole-file and per-item paths.
    fn reports(source: &str, dialect: &str) -> Vec<(String, String)> {
        let collect = |result: crate::analyser::AnalysisResult| {
            result
                .diagnostics
                .iter()
                .filter(|d| d.code.as_str() == "W234")
                .map(|d| {
                    let text = &source[d.span.start() as usize..d.span.end() as usize];
                    (text.to_owned(), d.message.clone())
                })
                .collect::<Vec<_>>()
        };
        let whole = collect(Analyser::new().analyse(source, dialect));
        let per_item = collect(Analyser::new().analyse_per_item(source, dialect));
        assert_eq!(whole, per_item, "{dialect}: {source}");
        whole
    }

    fn marked(source: &str, dialect: &str) -> Vec<String> {
        reports(source, dialect)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }

    fn rule(condition: &str) -> String {
        format!("when HTTP_REQUEST {{\n    if {{{condition}}} {{ pool p }}\n}}\n")
    }

    /// Each raises in tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.
    #[test]
    fn a_literal_string_operand_is_reported_in_every_release() {
        for dialect in TCL {
            for operand in [
                r#"! "abc""#,
                r#"!"abc""#,
                r#"- "abc""#,
                r#"+ "/x""#,
                r#"~ "abc""#,
                r#"! """#,
                "! {abc}",
                r#"! "o""#,
                r#"! "1abc""#,
                r#"! "a b""#,
                r#"! ("abc""#,
            ] {
                let close = if operand.contains('(') { ")" } else { "" };
                let source = format!("set r [expr {{{operand}{close}}}]\n");
                assert_eq!(marked(&source, dialect), [operand], "{dialect}: {source}");
            }
        }
    }

    /// None of these raises for a string operand in those releases.
    #[test]
    fn an_operand_that_may_be_a_number_is_silent() {
        for dialect in TCL {
            for expression in [
                r#"! "1""#,
                r#"! " 1 ""#,
                r#"! "true""#,
                r#"! "of""#,
                r#"- "1e3""#,
                r#"- "0x10""#,
                r#"! "0x1.8""#,
                r#"! "-0x1p3""#,
                "! $x",
                r#"! "$x""#,
                r#"! "\x31""#,
                "! [string length $x]",
                "! [string trim $x]",
                r#"! ("abc" eq "z")"#,
                r#"0 && ! "abc""#,
                r#"1 ? 2 : ! "abc""#,
                r#""abc" eq "- abc""#,
            ] {
                let source = format!("set x 1\nset r [expr {{{expression}}}]\n");
                assert!(marked(&source, dialect).is_empty(), "{dialect}: {source}");
            }
        }
    }

    /// BIG-IP 21.1.0.4 groups `! "abc" contains "z"` as `(! "abc") contains
    /// "z"` and raises.
    #[test]
    fn a_path_before_a_word_comparison_gets_the_precedence_hint() {
        for op in ["!", "not"] {
            for getter in ["[HTTP::uri]", "[HTTP::uri -normalized]", "[HTTP::path]"] {
                for comparison in ["contains", "starts_with", "ends_with", "eq", "matches_glob"] {
                    let source = rule(&format!(r#"{op} {getter} {comparison} "/admin""#));
                    let found = reports(&source, "f5-irules");
                    assert_eq!(found.len(), 1, "{source}");
                    assert_eq!(found[0].0, format!("{op} {getter}"));
                    assert!(
                        found[0].1.ends_with(&format!("write !(A {comparison} B).")),
                        "{}",
                        found[0].1
                    );
                }
            }
        }
    }

    /// The address, word, PEM and channel shapes raise in every pinned Tcl.
    #[test]
    fn a_command_that_never_returns_a_number_is_reported() {
        for call in [
            "[http_uri]",
            "[IP::client_addr]",
            "[client_addr]",
            "[AAA::acct_result $id]",
            "[AAA::auth_result $id]",
            "[ASM::captcha_status]",
            "[ASM::login_status]",
            "[ASM::status]",
            "[ASM::severity]",
            "[BOTDEFENSE::captcha_status]",
            "[BOTDEFENSE::cookie_status]",
            "[BOTDEFENSE::client_class]",
            "[BOTDEFENSE::client_type]",
            "[DNS::rpz_policy]",
            "[JSON::type $e]",
            "[X509::subject_public_key_type $c]",
            "[X509::whole $c]",
        ] {
            let source = rule(&format!(r#"! {call} eq "x""#));
            assert_eq!(marked(&source, "f5-irules"), [format!("! {call}")]);
        }
        for dialect in TCL {
            for call in ["[pwd]", "[open $f]", "[socket $h 80]"] {
                let source = format!("if {{![catch {{}}] && !{call}}} {{}}\n");
                assert_eq!(marked(&source, dialect), [format!("!{call}")], "{dialect}");
            }
        }
    }

    #[test]
    fn the_hint_needs_a_negated_left_operand() {
        for condition in [
            "![HTTP::uri]",
            r#"- [HTTP::uri] eq "x""#,
            r#""x" eq ![HTTP::uri]"#,
            "![HTTP::uri] and 1",
        ] {
            let found = reports(&rule(condition), "f5-irules");
            assert_eq!(found.len(), 1, "{condition}");
            assert!(!found[0].1.contains("write"), "{}", found[0].1);
        }
    }

    #[test]
    fn a_rule_that_runs_is_silent() {
        for condition in [
            r#"!([HTTP::uri] contains "/admin")"#,
            r#"not ([HTTP::uri] contains "/admin")"#,
            r#"not 1 starts_with """#,
            r#"! [HTTP::host] contains "x""#,
            r#"! [HTTP::method] eq "GET""#,
            r#"! [http_version] eq "HTTP/1.1""#,
            r#"! [IP::server_addr] eq "10.0.0.1""#,
            r#"! [IP::remote_addr] eq "10.0.0.1""#,
            r#"! [X509::subject $c commonName] eq "x""#,
            r#"[HTTP::uri] contains "x""#,
            "! [HTTP::uri /new]",
        ] {
            assert!(
                marked(&rule(condition), "f5-irules").is_empty(),
                "{condition}"
            );
        }
        let own = "proc HTTP::uri {} { return 1 }\nexpr {! [HTTP::uri]}\n";
        assert!(marked(own, "tcl8.6").is_empty());
    }

    #[test]
    fn a_deep_expression_returns() {
        let source = format!("expr {{{}\"abc\"}}\n", "!".repeat(3000));
        let _ = marked(&source, "tcl9.0");
    }
}
