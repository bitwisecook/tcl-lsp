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

//! Structured AST for Tcl `[expr]` expressions.
//!
//! Replaces the opaque `String` representation used in the compiler's
//! `Statement::AssignExpr.expr`, `IfClause.condition`,
//! `Statement::For.condition`, and `Terminator::Branch.condition`.
//! Parsed once at lowering time, then walked by downstream analyses
//! (SSA, SCCP, type inference, shimmer).
//!
//! The [`ExprNode::Raw`] variant is a fallback for any expression the
//! parser cannot handle — every consumer must treat it as "give up,
//! use the string".

use std::collections::HashSet;

use tcl_lexer::{Lexer, LexerConfig, SourceMap, TokenType};

use tcl_lexer::variable_names::variable_reference_root_bytes;

pub use crate::{BinOp, ExprOffset, ExprText, UnaryOp};

/// Native expression tree with original byte leaves and byte offsets.
pub type NativeExprNode = ExprNode<Vec<u8>>;

// AST nodes

/// An expression AST node.
///
/// This is a sum type covering every expression construct the parser
/// can produce, plus [`Self::Raw`] as the "give up" fallback. Expression
/// trees are immutable once built (no interior mutability). Recursive
/// children are `Box<ExprNode>` to keep the enum size bounded.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExprNode<Text = String> {
    /// Integer, float, or boolean literal.
    Literal {
        /// Source text of the literal.
        text: Text,
        /// Start offset within expression text.
        start: ExprOffset,
        /// End offset within expression text.
        end: ExprOffset,
    },

    /// Quoted or braced string literal (`"..."` or `{...}`).
    String {
        /// Source text including delimiters.
        text: Text,
        /// Start offset within expression text.
        start: ExprOffset,
        /// End offset within expression text.
        end: ExprOffset,
    },

    /// A word already reduced to its **value**, carrying the compiled-word
    /// substitution convention rather than expression-source semantics.
    ///
    /// The expression parser never produces this: it is an IR-level operand for
    /// a construct whose operand is a *word*, not an expression — today only a
    /// `switch` subject, which `TclCompileSwitchCmd` pushes through
    /// `TclCompileTokens`. [`Self::String`] cannot carry it, because that
    /// variant's text is *source including delimiters* and a value that merely
    /// looks like a braced word (`switch -- "{abc}"`, whose value is the
    /// five-character `{abc}`) is then read back as one and stripped.
    ///
    /// The two conventions really do differ, which is why re-encoding the
    /// value as a `String` operand is not an option either: under the
    /// compiled-word rule a surviving bare `$` is data and only `${…}`
    /// substitutes, while an expression's quoted operand substitutes `$var`
    /// too.
    CompiledWord {
        /// The word's value.
        text: Text,
        /// Whether the word was braced, so its value suppresses substitution
        /// outright.
        braced: bool,
    },

    /// Variable reference (`$var`, `${var}`, `$arr(idx)`).
    Var {
        /// Full text including `$`.
        text: Text,
        /// Normalised base name.
        name: Text,
        /// Start offset within expression text.
        start: ExprOffset,
        /// End offset within expression text.
        end: ExprOffset,
    },

    /// Command substitution `[cmd ...]` — opaque boundary.
    Command {
        /// Full text including brackets.
        text: Text,
        /// Start offset within expression text.
        start: ExprOffset,
        /// End offset within expression text.
        end: ExprOffset,
    },

    /// Binary operator application.
    Binary {
        /// The operator.
        op: BinOp,
        /// Left operand.
        left: Box<ExprNode<Text>>,
        /// Right operand.
        right: Box<ExprNode<Text>>,
    },

    /// Unary operator application.
    Unary {
        /// The operator.
        op: UnaryOp,
        /// The operand.
        operand: Box<ExprNode<Text>>,
    },

    /// Ternary conditional `cond ? true_val : false_val`.
    Ternary {
        /// Condition expression.
        condition: Box<ExprNode<Text>>,
        /// Value when condition is true.
        true_branch: Box<ExprNode<Text>>,
        /// Value when condition is false.
        false_branch: Box<ExprNode<Text>>,
    },

    /// Math function call: `sin($x)`, `int($y)`, `max($a, $b)`.
    Call {
        /// Function name.
        function: Text,
        /// Arguments.
        args: Vec<ExprNode<Text>>,
        /// Start offset within expression text.
        start: ExprOffset,
        /// End offset within expression text.
        end: ExprOffset,
    },

    /// Fallback: unparseable expression preserved as raw text.
    ///
    /// Every consumer must handle this as "give up" — returning the
    /// same result as the old string-based analysis.
    Raw {
        /// Original expression text.
        text: Text,
    },
}

impl<Text: AsRef<[u8]>> ExprNode<Text> {
    /// Whether this tree, the parse of `source`, is one constant in
    /// parentheses. A compiled `expr` command from 8.5 folds it to the value
    /// as written: `expr {(1.50)}` is `1.50`, though `expr {1.50}` is `1.5`.
    #[must_use]
    pub fn is_parenthesised_constant(&self, source: &[u8]) -> bool {
        let source = source.trim_ascii();
        if !source.starts_with(b"(") || !self.has_constant_operands() {
            return false;
        }
        let mut depth = 0_u32;
        let mut quoted = false;
        let mut at = 0;
        while at < source.len() {
            match source[at] {
                b'\\' => at += 1,
                b'"' => quoted = !quoted,
                b'(' if !quoted => depth += 1,
                b')' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        return at + 1 == source.len();
                    }
                }
                _ => {}
            }
            at += 1;
        }
        false
    }

    /// Whether nothing in the tree is read or called when it is evaluated.
    fn has_constant_operands(&self) -> bool {
        match self {
            Self::Literal { .. } => true,
            Self::String { text, .. } => {
                let text = text.as_ref();
                text.starts_with(b"{") || !text.iter().any(|byte| matches!(byte, b'$' | b'['))
            }
            Self::Unary { operand, .. } => operand.has_constant_operands(),
            Self::Binary { left, right, .. } => {
                left.has_constant_operands() && right.has_constant_operands()
            }
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                condition.has_constant_operands()
                    && true_branch.has_constant_operands()
                    && false_branch.has_constant_operands()
            }
            _ => false,
        }
    }
}

impl<Text> ExprNode<Text> {
    /// Whether the value can be an operand of `**` as it was written, which
    /// `CompileExprTree` returns without `INST_TRY_CVT_TO_NUMERIC`: `0x10 ** 1`
    /// is `0x10`, though `1 ? 0x10 ** 1 : 0` is `16`.
    #[must_use]
    pub fn returns_first_power(&self) -> bool {
        match self {
            Self::Binary { op, .. } => *op == BinOp::Pow,
            Self::Ternary {
                true_branch,
                false_branch,
                ..
            } => {
                !true_branch.needs_numeric_result_conversion()
                    && !false_branch.needs_numeric_result_conversion()
                    && (true_branch.returns_first_power() || false_branch.returns_first_power())
            }
            _ => false,
        }
    }

    /// The operands in the tree whose truth a compiled jump tests: each side
    /// of `&&` and `||` and the condition of `?:`.
    #[must_use]
    pub fn jump_operands(&self) -> Vec<&Self> {
        let mut found = Vec::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            match node {
                Self::Unary { operand, .. } => pending.push(operand),
                Self::Binary { op, left, right } => {
                    if matches!(op, BinOp::And | BinOp::Or) {
                        found.extend([&**left, &**right]);
                    }
                    pending.extend([&**left, &**right]);
                }
                Self::Ternary {
                    condition,
                    true_branch,
                    false_branch,
                } => {
                    found.push(condition);
                    pending.extend([&**condition, &**true_branch, &**false_branch]);
                }
                Self::Call { args, .. } => pending.extend(args),
                _ => {}
            }
        }
        found
    }

    /// Whether this node consists of a numeric or Boolean literal,
    /// optionally preceded by a unary sign. This classifies syntax only.
    #[must_use]
    pub fn is_signed_or_unsigned_literal(&self) -> bool {
        match self {
            ExprNode::Literal { .. } => true,
            ExprNode::Unary {
                op: UnaryOp::Pos | UnaryOp::Neg,
                operand,
                ..
            } => {
                matches!(operand.as_ref(), ExprNode::Literal { .. })
            }
            _ => false,
        }
    }

    /// Scalar leaf results need numeric conversion independently of command spelling,
    /// and so does a ternary with such a leaf for either value.
    /// Opaque fallback text remains conservative; checked Native syntax validates it separately.
    #[must_use]
    pub fn needs_numeric_result_conversion(&self) -> bool {
        match self {
            Self::Ternary {
                true_branch,
                false_branch,
                ..
            } => {
                true_branch.needs_numeric_result_conversion()
                    || false_branch.needs_numeric_result_conversion()
            }
            Self::Binary { .. } | Self::Unary { .. } | Self::CompiledWord { .. } => false,
            _ => true,
        }
    }

    /// Change leaf ownership without changing operators, ordering or offsets.
    /// This projection grants no source parsing or native implementation proof.
    pub fn map_text<Output>(self, mut convert: impl FnMut(Text) -> Output) -> ExprNode<Output> {
        self.map_text_with(&mut convert)
    }

    fn map_text_with<Output>(self, convert: &mut impl FnMut(Text) -> Output) -> ExprNode<Output> {
        match self {
            Self::Literal { text, start, end } => ExprNode::Literal {
                text: convert(text),
                start,
                end,
            },
            Self::String { text, start, end } => ExprNode::String {
                text: convert(text),
                start,
                end,
            },
            Self::CompiledWord { text, braced } => ExprNode::CompiledWord {
                text: convert(text),
                braced,
            },
            Self::Var {
                text,
                name,
                start,
                end,
            } => ExprNode::Var {
                text: convert(text),
                name: convert(name),
                start,
                end,
            },
            Self::Command { text, start, end } => ExprNode::Command {
                text: convert(text),
                start,
                end,
            },
            Self::Binary { op, left, right } => ExprNode::Binary {
                op,
                left: Box::new(left.map_text_with(convert)),
                right: Box::new(right.map_text_with(convert)),
            },
            Self::Unary { op, operand } => ExprNode::Unary {
                op,
                operand: Box::new(operand.map_text_with(convert)),
            },
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => ExprNode::Ternary {
                condition: Box::new(condition.map_text_with(convert)),
                true_branch: Box::new(true_branch.map_text_with(convert)),
                false_branch: Box::new(false_branch.map_text_with(convert)),
            },
            Self::Call {
                function,
                args,
                start,
                end,
            } => ExprNode::Call {
                function: convert(function),
                args: args
                    .into_iter()
                    .map(|arg| arg.map_text_with(convert))
                    .collect(),
                start,
                end,
            },
            Self::Raw { text } => ExprNode::Raw {
                text: convert(text),
            },
        }
    }
}

/// The body of a `"…"` [`ExprNode::String`] operand, or `None` for a `{…}`
/// one.
///
/// The variant spans both spellings and keeps its delimiters, and only the
/// quoted form substitutes `$var`, `[cmd]` and backslashes: tclsh 8.6.18 and
/// 9.0.4 print `pre5` for `set x 5; expr {"pre$x"}` and `pre$x` for the
/// braced `{pre$x}`. Every consumer that reduces the variant to a value or
/// walks its substitutions reads this one rule.
#[must_use]
pub fn quoted_string_body(text: &str) -> Option<&str> {
    text.strip_prefix('"')?.strip_suffix('"')
}

/// A string operand's body when it is its value in every dialect: a `"…"`
/// body with nothing to substitute, or a `{…}` body with no backslash-newline
/// (which folds to a space in Tcl and stays as written in Jim). `None` when
/// substitution or the dialect decides the value, so a consumer that needs a
/// constant declines instead of reading the spelling.
#[must_use]
pub fn fixed_string_body(body: &str, substitutes: bool) -> Option<&str> {
    let fixed = if substitutes {
        !body.contains(['$', '[', '\\'])
    } else {
        !body.contains("\\\n")
    };
    fixed.then_some(body)
}

/// [`fixed_string_body`] for an [`ExprNode::String`]'s source text.
#[must_use]
pub fn fixed_string_operand(text: &str) -> Option<&str> {
    match quoted_string_body(text) {
        Some(body) => fixed_string_body(body, true),
        None => tcl_lexer::word_parts::whole_braced_word(text)
            .and_then(|body| fixed_string_body(body, false)),
    }
}

/// The prefix of [`ExprNode::substituted_word`]'s command text.
const SUBSTITUTED_WORD_PREFIX: &str = "[expr \"";
/// Its suffix.
const SUBSTITUTED_WORD_SUFFIX: &str = "\"]";

impl ExprNode {
    /// The condition C compiles for a word that is not a simple word
    /// (`TclCompileExprWords`): the word is substituted and its value is
    /// evaluated as an expression, which is `[expr "<word>"]`. `word` is the
    /// word's spelling without its own quotes; a bare `"` in it is written
    /// `\x22` so [`Self::substituted_word_source`] can recover the word.
    #[must_use]
    pub fn substituted_word(word: &str) -> Self {
        let mut text = String::with_capacity(word.len() + 10);
        text.push_str(SUBSTITUTED_WORD_PREFIX);
        let mut depth = 0usize;
        let mut chars = word.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    text.push(c);
                    if let Some(next) = chars.next() {
                        text.push(next);
                    }
                    continue;
                }
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                '"' if depth == 0 => {
                    text.push_str("\\x22");
                    continue;
                }
                _ => {}
            }
            text.push(c);
        }
        text.push_str(SUBSTITUTED_WORD_SUFFIX);
        let end = ExprOffset::try_from(text.len()).unwrap_or(ExprOffset::MAX);
        Self::Command {
            text,
            start: 0,
            end,
        }
    }

    /// The word a [`Self::substituted_word`] node evaluates, for an analysis
    /// that reads the condition as written.
    #[must_use]
    pub fn substituted_word_source(&self) -> Option<String> {
        let Self::Command { text, .. } = self else {
            return None;
        };
        let word = text
            .strip_prefix(SUBSTITUTED_WORD_PREFIX)?
            .strip_suffix(SUBSTITUTED_WORD_SUFFIX)?;
        Some(word.replace("\\x22", "\""))
    }

    /// Whether this is an operation C Tcl folds at compile time when its
    /// operands are constant: arithmetic, shift, bitwise, logical, and
    /// numeric comparison, and the standard unary operators. String
    /// comparison, list membership and every iRules operator are not.
    #[must_use]
    pub const fn is_foldable_operation(&self) -> bool {
        match self {
            Self::Binary { op, .. } => matches!(
                op,
                BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Div
                    | BinOp::Mod
                    | BinOp::Pow
                    | BinOp::LShift
                    | BinOp::RShift
                    | BinOp::BitAnd
                    | BinOp::BitOr
                    | BinOp::BitXor
                    | BinOp::And
                    | BinOp::Or
                    | BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
            ),
            Self::Unary { op, .. } => matches!(
                op,
                UnaryOp::Neg | UnaryOp::Pos | UnaryOp::BitNot | UnaryOp::Not
            ),
            _ => false,
        }
    }

    /// Whether this is an operator expression over literals only: no
    /// variable, command, or math-function call, and no quoted operand that
    /// substitutes.
    #[must_use]
    pub fn is_constant(&self) -> bool {
        match self {
            Self::Literal { .. } => true,
            Self::String { text, .. } => {
                text.starts_with('{') || !(text.contains('$') || text.contains('['))
            }
            Self::Binary { left, right, .. } => left.is_constant() && right.is_constant(),
            Self::Unary { operand, .. } => operand.is_constant(),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => condition.is_constant() && true_branch.is_constant() && false_branch.is_constant(),
            _ => false,
        }
    }

    /// The outermost operations of this expression C folds at compile time
    /// ([`Self::is_foldable_operation`] over [`Self::is_constant`] operands),
    /// in order.
    #[must_use]
    pub fn folded_operations(&self) -> Vec<&ExprNode> {
        if self.is_foldable_operation() && self.is_constant() {
            return vec![self];
        }
        match self {
            Self::Binary { left, right, .. } => {
                let mut folded = left.folded_operations();
                folded.extend(right.folded_operations());
                folded
            }
            Self::Unary { operand, .. } => operand.folded_operations(),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => [condition, true_branch, false_branch]
                .into_iter()
                .flat_map(|node| node.folded_operations())
                .collect(),
            Self::Call { args, .. } => args.iter().flat_map(ExprNode::folded_operations).collect(),
            _ => Vec::new(),
        }
    }

    /// Recursively extract variable names from this expression AST.
    ///
    /// This is the structured replacement for the scattered
    /// `tokenise_expr()` -> scan-for-variables patterns.
    ///
    /// The `Raw` fallback text is re-lexed under the **default** grammar:
    /// this form is for callers that genuinely carry no document grammar.
    /// A caller that has one must use [`Self::vars_with_grammar`].
    /// Test-only: the default-grammar form. Production callers hold the
    /// document's grammar and use [`Self::vars_with_grammar`].
    #[cfg(test)]
    #[must_use]
    pub fn vars(&self) -> HashSet<String> {
        self.vars_with_grammar(tcl_dialect::LexerGrammar::default()) // dialect-drift-ok: #[cfg(test)] convenience
    }

    /// [`Self::vars`] with the document's grammar, used to re-lex the `Raw`
    /// fallback text (unparsed Tcl preserved verbatim) the way the rest of
    /// the document is read.
    #[must_use]
    pub fn vars_with_grammar(&self, grammar: tcl_dialect::LexerGrammar) -> HashSet<String> {
        self.vars_with_config(LexerConfig::from_grammar(grammar))
    }

    /// [`Self::vars_with_grammar`] with the caller's exact lexer
    /// configuration. This preserves non-profile grammar overrides when a
    /// [`Self::Raw`] fallback has to be re-lexed.
    #[must_use]
    pub fn vars_with_config(&self, config: LexerConfig) -> HashSet<String> {
        let mut result = HashSet::new();
        // `Raw` nodes own local expression text. Keep every grammar axis, but
        // never apply a caller's source offsets or whole-file BOM prologue rule
        // to that detached buffer.
        self.collect_vars(config.nested().normalized(), &mut result);
        result
    }

    /// Original variable syntax under the actual lexer configuration.
    ///
    /// `Var.name` is a base/dependency label. This projection preserves the
    /// complete braced name and the unevaluated array index separately; it
    /// never identifies a physical cell or evaluates index substitutions.
    /// Malformed or non-variable leaves provide no reference.
    pub fn variable_reference(
        &self,
        config: LexerConfig,
    ) -> Result<Option<tcl_lexer::word_parts::RawVarRef<'_>>, &'static str> {
        let Self::Var { text, .. } = self else {
            return Ok(None);
        };
        tcl_lexer::word_parts::whole_var_ref(text.as_bytes(), config)
    }

    /// Direct variable occurrences in source traversal order.
    ///
    /// Command substitutions, quoted words and recovery text own separate
    /// evaluation protocols. Enumerating these leaves grants no execution or
    /// read proof; positioned consumers must resolve each original occurrence.
    #[must_use]
    pub fn variable_nodes(&self) -> Vec<&Self> {
        self.evaluation_nodes()
            .into_iter()
            .filter(|node| matches!(node, Self::Var { .. }))
            .collect()
    }

    /// Typed evaluation nodes in source order, including word operands and
    /// opaque boundaries. This traversal supplies no execution or read proof.
    #[must_use]
    pub fn evaluation_nodes(&self) -> Vec<&Self> {
        let mut pending = vec![self];
        let mut nodes = Vec::new();
        while let Some(node) = pending.pop() {
            nodes.push(node);
            match node {
                Self::Binary { left, right, .. } => {
                    pending.push(right);
                    pending.push(left);
                }
                Self::Unary { operand, .. } => pending.push(operand),
                Self::Ternary {
                    condition,
                    true_branch,
                    false_branch,
                } => {
                    pending.push(false_branch);
                    pending.push(true_branch);
                    pending.push(condition);
                }
                Self::Call { args, .. } => pending.extend(args.iter().rev()),
                _ => {}
            }
        }
        nodes
    }

    /// Native lexical extent of one positioned expression variable reference.
    /// The expression lexer retains inclusive token ends; the variable scanner
    /// owns the source-span convention for bare, braced and array references.
    /// Reconstructed or malformed leaves provide no authored extent.
    #[must_use]
    pub fn variable_source_span(
        &self,
        expression_base: u32,
        config: tcl_lexer::LexerConfig,
    ) -> Option<tcl_lexer::Span> {
        let Self::Var {
            text, start, end, ..
        } = self
        else {
            return None;
        };
        let width = u32::try_from(text.len()).ok()?;
        if start.checked_add(width.checked_sub(1)?)? != *end {
            return None;
        }
        let reference = tcl_lexer::word_parts::scan_var_ref(text.as_bytes(), 0, config).ok()??;
        if reference.next != text.len() {
            return None;
        }
        reference.source_span(text.as_bytes(), 0, expression_base.checked_add(*start)?)
    }

    /// Every direct variable-reference range in this parsed expression.
    ///
    /// Offsets retain the expression lexer's inclusive-end convention. A
    /// command substitution remains an opaque Tcl-script boundary: variables
    /// inside it belong to the script walker that executes that command, not
    /// to the surrounding expression. Quoted-string substitutions are exposed
    /// separately by [`Self::quoted_string_spans`], because their Tcl word
    /// grammar needs the resolved lexer profile.
    #[must_use]
    pub fn variable_spans(&self) -> Vec<(ExprOffset, ExprOffset)> {
        let mut out = Vec::new();
        self.collect_variable_spans(&mut out);
        out
    }

    /// Every double-quoted string operand's inclusive source range.
    ///
    /// A quoted operand is evaluated as a Tcl substitution context by
    /// `expr`; a braced operand is not. The expression lexer intentionally
    /// keeps both forms as opaque strings, so the profile-aware substitution
    /// owner uses these raw source ranges to re-enter only quoted interiors
    /// through the shared Tcl lexer.
    #[must_use]
    pub fn quoted_string_spans(&self) -> Vec<(ExprOffset, ExprOffset)> {
        let mut out = Vec::new();
        self.collect_quoted_string_spans(&mut out);
        out
    }

    /// Collect the raw text of every command substitution in this expr AST
    /// (each an `[cmd …]` form, brackets included).  Used to recover the side
    /// effects / reads of command substitutions evaluated inside an
    /// expression — they run in the current scope.
    #[must_use]
    pub fn command_texts(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_command_texts(&mut out);
        out
    }

    /// Every math-function application in this expression, innermost included,
    /// as `(name, name_start_offset, arg_count)`.  A `sin($x)` dispatches to
    /// the command `::tcl::mathfunc::sin`, so a consumer maps the offset back
    /// to source to reach that command (definition, references, arity) and to
    /// gate the function against the dialect's available set.  The offset is
    /// the function-name token's start within the expression text this node
    /// was parsed from; the name is returned verbatim because mathfunc lookup
    /// is case-sensitive.
    #[must_use]
    pub fn function_calls(&self) -> Vec<(&str, ExprOffset, usize)> {
        let mut out = Vec::new();
        self.collect_function_calls(&mut out);
        out
    }

    fn collect_function_calls<'a>(&'a self, out: &mut Vec<(&'a str, ExprOffset, usize)>) {
        match self {
            Self::Call {
                function,
                args,
                start,
                ..
            } => {
                out.push((function.as_str(), *start, args.len()));
                for arg in args {
                    arg.collect_function_calls(out);
                }
            }
            Self::Binary { left, right, .. } => {
                left.collect_function_calls(out);
                right.collect_function_calls(out);
            }
            Self::Unary { operand, .. } => operand.collect_function_calls(out),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                condition.collect_function_calls(out);
                true_branch.collect_function_calls(out);
                false_branch.collect_function_calls(out);
            }
            // A `[cmd …]` substitution is an opaque boundary (its own commands
            // are walked at the script level); literals, strings, variables,
            // and unparsed fallback text hold no function calls.
            Self::Command { .. }
            | Self::Literal { .. }
            | Self::String { .. }
            | Self::CompiledWord { .. }
            | Self::Var { .. }
            | Self::Raw { .. } => {}
        }
    }

    fn collect_command_texts(&self, out: &mut Vec<String>) {
        match self {
            Self::Command { text, .. } => {
                if !text.is_empty() {
                    out.push(text.clone());
                }
            }
            Self::Binary { left, right, .. } => {
                left.collect_command_texts(out);
                right.collect_command_texts(out);
            }
            Self::Unary { operand, .. } => operand.collect_command_texts(out),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                condition.collect_command_texts(out);
                true_branch.collect_command_texts(out);
                false_branch.collect_command_texts(out);
            }
            Self::Call { args, .. } => {
                for arg in args {
                    arg.collect_command_texts(out);
                }
            }
            Self::Var { .. }
            | Self::Literal { .. }
            | Self::String { .. }
            | Self::CompiledWord { .. }
            | Self::Raw { .. } => {}
        }
    }

    fn collect_variable_spans(&self, out: &mut Vec<(ExprOffset, ExprOffset)>) {
        match self {
            Self::Var { start, end, .. } => out.push((*start, *end)),
            Self::Binary { left, right, .. } => {
                left.collect_variable_spans(out);
                right.collect_variable_spans(out);
            }
            Self::Unary { operand, .. } => operand.collect_variable_spans(out),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                condition.collect_variable_spans(out);
                true_branch.collect_variable_spans(out);
                false_branch.collect_variable_spans(out);
            }
            Self::Call { args, .. } => {
                for arg in args {
                    arg.collect_variable_spans(out);
                }
            }
            Self::Command { .. }
            | Self::Literal { .. }
            | Self::String { .. }
            | Self::CompiledWord { .. }
            | Self::Raw { .. } => {}
        }
    }

    fn collect_quoted_string_spans(&self, out: &mut Vec<(ExprOffset, ExprOffset)>) {
        match self {
            Self::String { text, start, end } if quoted_string_body(text).is_some() => {
                out.push((*start, *end));
            }
            Self::Binary { left, right, .. } => {
                left.collect_quoted_string_spans(out);
                right.collect_quoted_string_spans(out);
            }
            Self::Unary { operand, .. } => operand.collect_quoted_string_spans(out),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                condition.collect_quoted_string_spans(out);
                true_branch.collect_quoted_string_spans(out);
                false_branch.collect_quoted_string_spans(out);
            }
            Self::Call { args, .. } => {
                for arg in args {
                    arg.collect_quoted_string_spans(out);
                }
            }
            Self::Command { .. }
            | Self::Literal { .. }
            | Self::String { .. }
            | Self::CompiledWord { .. }
            | Self::Var { .. }
            | Self::Raw { .. } => {}
        }
    }

    /// Recursive variable collection helper.
    fn collect_vars(&self, config: LexerConfig, out: &mut HashSet<String>) {
        self.collect_vars_with(Some(config), &|_text, name| name.to_owned(), out);
    }

    /// Test-only: the default-grammar form. Production callers hold the
    /// document's grammar and use the `_with_grammar` sibling.
    #[cfg(test)]
    /// Every variable read in this expression, **element-qualified**: a
    /// constant-keyed array element reports as its own variable `base(key)`,
    /// a dynamic one as the bare base — the SSA-side counterpart of
    /// [`Self::vars`], which normalises every reference to its base.
    /// The `Raw` fallback text is re-lexed under the **default** grammar:
    /// this form is for callers that genuinely carry no document grammar.
    /// A caller that has one must use
    /// [`Self::vars_element_qualified_with_grammar`].
    #[must_use]
    pub fn vars_element_qualified(&self) -> HashSet<String> {
        self.vars_element_qualified_with_grammar(tcl_dialect::LexerGrammar::default()) // dialect-drift-ok: #[cfg(test)] convenience
    }

    /// [`Self::vars_element_qualified`] with the document's grammar, used to
    /// re-lex the `Raw` fallback text.
    #[must_use]
    pub fn vars_element_qualified_with_grammar(
        &self,
        grammar: tcl_dialect::LexerGrammar,
    ) -> HashSet<String> {
        self.vars_element_qualified_with_config(LexerConfig::from_grammar(grammar))
    }

    /// [`Self::vars_element_qualified_with_grammar`] with the caller's exact
    /// lexer configuration. This is the preferred form when a document or
    /// compilation-unit config is already available.
    #[must_use]
    pub fn vars_element_qualified_with_config(&self, config: LexerConfig) -> HashSet<String> {
        let mut result = HashSet::new();
        self.collect_vars_with(
            Some(config.nested().normalized()),
            &|text, _name| {
                tcl_lexer::variable_names::element_var_name_braced_for_style(
                    text,
                    false,
                    config.braced_var,
                )
                .to_owned()
            },
            &mut result,
        );
        result
    }

    /// Every variable read this expression **proves structurally**, with no
    /// re-lex of the [`Self::Raw`] fallback text.
    ///
    /// [`Self::vars_with_grammar`] re-lexes `Raw` under the document's
    /// grammar so liveness sees a read hidden in unparsed text. A caller
    /// that already treats the presence of any `Raw` node as an *unbounded*
    /// read gains nothing from that enumeration — and, holding no document
    /// grammar of its own, would have to invent one to get it
    /// (`docs/design/registry/dialect-profile-model.md` §2.5: a document's grammar is
    /// born once at the ingress and threaded, never defaulted). So this walk
    /// stops at `Raw` exactly as it stops at [`Self::Command`], and needs no
    /// grammar at all.
    #[must_use]
    pub fn vars_parsed_only(&self) -> HashSet<String> {
        let mut result = HashSet::new();
        self.collect_vars_with(None, &|_text, name| name.to_owned(), &mut result);
        result
    }

    /// The shared walk under [`Self::vars`] / [`Self::vars_element_qualified`]:
    /// `pick` maps a `Var` node's `(text, name)` to the reported name.
    ///
    /// `config` is the document's exact lexer configuration used to re-lex the
    /// `Raw` fallback text; `None` stops the walk at `Raw` instead
    /// ([`Self::vars_parsed_only`]).
    fn collect_vars_with(
        &self,
        config: Option<LexerConfig>,
        pick: &dyn Fn(&str, &str) -> String,
        out: &mut HashSet<String>,
    ) {
        match self {
            Self::Var { text, name, .. } => {
                let picked = pick(text, name);
                if !picked.is_empty() {
                    out.insert(picked);
                }
            }
            Self::Binary { left, right, .. } => {
                left.collect_vars_with(config, pick, out);
                right.collect_vars_with(config, pick, out);
            }
            Self::Unary { operand, .. } => {
                operand.collect_vars_with(config, pick, out);
            }
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                condition.collect_vars_with(config, pick, out);
                true_branch.collect_vars_with(config, pick, out);
                false_branch.collect_vars_with(config, pick, out);
            }
            Self::Call { args, .. } => {
                for arg in args {
                    arg.collect_vars_with(config, pick, out);
                }
            }
            // Command substitutions may contain variable references,
            // but extracting them requires script-level analysis that
            // lives in the SSA module. At the pure-AST level we stop
            // at the command boundary.
            // `CompiledWord` is a leaf here for the same reason `String` is:
            // the walk reads *expression* variable operands, and a compiled
            // word's `${…}` is resolved by the word substitution rule rather
            // than by this grammar.
            Self::Command { .. }
            | Self::Literal { .. }
            | Self::String { .. }
            | Self::CompiledWord { .. } => {}
            // Raw fallback text is unparsed Tcl (e.g. a `switch -- $col`
            // subject preserved verbatim). Re-lex it and collect
            // top-level `$var` references so liveness / unused-parameter
            // detection (W214) sees the read. Nested vars inside command
            // substitutions are left to the SSA layer, matching the
            // `Self::Command` policy above.
            Self::Raw { text } => {
                if let Some(config) = config {
                    collect_raw_vars_with(text, config, pick, out);
                }
            }
        }
    }
}

/// Re-lex raw fallback text and collect top-level `$var` references through
/// `pick` (the same `(text, base-name)` mapping as the AST walk).
fn collect_raw_vars_with(
    text: &str,
    config: LexerConfig,
    pick: &dyn Fn(&str, &str) -> String,
    out: &mut HashSet<String>,
) {
    let source_map = SourceMap::new(text);
    let Ok(tokens) = Lexer::with_config(text, config).tokenise_all() else {
        return;
    };
    for tok in &tokens {
        match tok.kind {
            TokenType::Var => {
                let start = tok.span.start() as usize;
                let Some(reference) =
                    tcl_lexer::word_parts::scan_var_ref(text.as_bytes(), start, config)
                        .ok()
                        .flatten()
                else {
                    continue;
                };
                if reference.source_span(text.as_bytes(), start, 0) != Some(tok.span) {
                    continue;
                }
                let Some(raw) = text.get(start..reference.next) else {
                    continue;
                };
                let Some(root) = variable_reference_root_bytes(raw.as_bytes(), config)
                    .ok()
                    .flatten()
                else {
                    continue;
                };
                let Ok(root) = std::str::from_utf8(root) else {
                    continue;
                };
                let picked = pick(raw, root);
                if !picked.is_empty() {
                    out.insert(picked);
                }
            }
            // Jim's `$(...)` is expression substitution, not a nested command.
            // Its inner variables belong to the enclosing expression just as a
            // directly-written `$x` does. `Command` deliberately remains opaque
            // here; nested script reads are owned by the SSA layer.
            TokenType::ExprSugar => {
                let inner = source_map.token_text(*tok);
                if !inner.is_empty() {
                    collect_raw_vars_with(inner, config, pick, out);
                }
            }
            _ => {}
        }
    }
}

// Rendering

/// Where a child sits under its parent, for deciding whether the child must be
/// parenthesised to keep the parent's parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChildSlot {
    /// Left operand of a binary operator.
    BinaryLeft(BinOp),
    /// Right operand of a binary operator.
    BinaryRight(BinOp),
    /// Operand of a unary operator.
    Unary,
    /// Condition of a ternary.
    TernaryCondition,
    /// Either branch of a ternary.
    TernaryBranch,
    /// Argument of a math-function call.
    CallArgument,
}

impl ChildSlot {
    /// Whether `child` in this slot needs parentheses to re-parse as the same
    /// tree. A ternary binds looser than every binary operator, so it needs
    /// them under any operator; a binary child needs them when it binds looser
    /// than its parent, or equally on the side its associativity does not
    /// group.
    #[must_use]
    pub fn needs_parens(self, child: &ExprNode) -> bool {
        match self {
            Self::BinaryLeft(parent) | Self::BinaryRight(parent) => {
                if matches!(child, ExprNode::Ternary { .. }) {
                    return true;
                }
                let ExprNode::Binary { op, .. } = child else {
                    return false;
                };
                let (parent_prec, child_prec) = (parent.precedence(), op.precedence());
                child_prec < parent_prec
                    || (child_prec == parent_prec
                        && parent.is_right_assoc() == matches!(self, Self::BinaryLeft(_)))
            }
            Self::Unary => matches!(child, ExprNode::Binary { .. } | ExprNode::Ternary { .. }),
            Self::TernaryCondition => matches!(child, ExprNode::Ternary { .. }),
            Self::TernaryBranch | Self::CallArgument => false,
        }
    }
}

impl ExprNode {
    /// Direct children with the slot each occupies, in source order.
    #[must_use]
    pub fn slotted_children(&self) -> Vec<(ChildSlot, &Self)> {
        match self {
            Self::Binary { op, left, right } => vec![
                (ChildSlot::BinaryLeft(*op), left.as_ref()),
                (ChildSlot::BinaryRight(*op), right.as_ref()),
            ],
            Self::Unary { operand, .. } => vec![(ChildSlot::Unary, operand.as_ref())],
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => vec![
                (ChildSlot::TernaryCondition, condition.as_ref()),
                (ChildSlot::TernaryBranch, true_branch.as_ref()),
                (ChildSlot::TernaryBranch, false_branch.as_ref()),
            ],
            Self::Call { args, .. } => args.iter().map(|a| (ChildSlot::CallArgument, a)).collect(),
            _ => Vec::new(),
        }
    }
}

fn render_child(slot: ChildSlot, child: &ExprNode) -> String {
    let text = render_expr(child);
    if slot.needs_parens(child) {
        format!("({text})")
    } else {
        text
    }
}

/// Round-trip an [`ExprNode`] back to source text.
///
/// Inserts parentheses where needed to preserve operator precedence
/// and associativity.
#[must_use]
pub fn render_expr(node: &ExprNode) -> String {
    match node {
        ExprNode::Literal { text, .. }
        | ExprNode::String { text, .. }
        | ExprNode::Var { text, .. }
        | ExprNode::Command { text, .. }
        | ExprNode::Raw { text } => text.clone(),

        // Rendered back as the *word*, so a diagnostic quoting the condition
        // reads as what was written: a braced word gets its braces, which is
        // also what stops `{a[nosuchcmd]} eq zz` reading as though the bracket
        // would run.
        ExprNode::CompiledWord { text, braced } => {
            if *braced {
                format!("{{{text}}}")
            } else {
                text.clone()
            }
        }

        ExprNode::Binary {
            op, left, right, ..
        } => {
            let left_text = render_child(ChildSlot::BinaryLeft(*op), left);
            let right_text = render_child(ChildSlot::BinaryRight(*op), right);
            format!("{left_text} {op} {right_text}")
        }

        ExprNode::Unary { op, operand } => {
            let prefix = op.as_str();
            let inner = render_child(ChildSlot::Unary, operand);
            // Word operators like `not` need a space before the operand.
            if prefix
                .as_bytes()
                .last()
                .is_some_and(u8::is_ascii_alphanumeric)
            {
                format!("{prefix} {inner}")
            } else {
                format!("{prefix}{inner}")
            }
        }

        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            format!(
                "{} ? {} : {}",
                render_child(ChildSlot::TernaryCondition, condition),
                render_expr(true_branch),
                render_expr(false_branch)
            )
        }

        ExprNode::Call { function, args, .. } => {
            let arg_text: Vec<String> = args.iter().map(render_expr).collect();
            format!("{function}({})", arg_text.join(", "))
        }
    }
}

/// Get the string form of an expression.
///
/// For [`ExprNode::Raw`] returns the original text directly; for structured
/// nodes, renders them via [`render_expr`].
#[must_use]
pub fn expr_text(node: &ExprNode) -> String {
    match node {
        ExprNode::Raw { text } => text.clone(),
        _ => render_expr(node),
    }
}

impl ExprNode {
    /// Inclusive lexical extent retained by the expression AST.
    /// Recovery/compiled leaves have no original geometry; the existing
    /// 256-node source-walk bound refuses deeper shapes. This is geometry
    /// only, not an original-source or evaluation receipt.
    #[must_use]
    pub fn lexical_source_extent(&self) -> Option<(u32, u32)> {
        fn extent(node: &ExprNode, depth: u32) -> Option<(u32, u32)> {
            // Native-stack safety net: walks the `ExprNode` tree, one
            // native frame per level. Past the cap, report an unknowable extent
            // (`None`) — the same conservative answer this function already returns
            // for a `Raw` child, so callers fall back to a coarser span rather than
            // crashing.
            if depth > 256 {
                return None;
            }
            match node {
                ExprNode::Literal { start, end, .. }
                | ExprNode::String { start, end, .. }
                | ExprNode::Var { start, end, .. }
                | ExprNode::Command { start, end, .. }
                | ExprNode::Call { start, end, .. } => Some((*start, *end)),
                ExprNode::Binary { left, right, .. } => {
                    let (ls, _) = extent(left, depth + 1)?;
                    let (_, re) = extent(right, depth + 1)?;
                    Some((ls, re))
                }
                ExprNode::Unary { operand, .. } => extent(operand, depth + 1),
                ExprNode::Ternary {
                    condition,
                    false_branch,
                    ..
                } => {
                    let (cs, _) = extent(condition, depth + 1)?;
                    let (_, fe) = extent(false_branch, depth + 1)?;
                    Some((cs, fe))
                }
                // `CompiledWord` carries no source span either: it is a *word* the IR
                // reduced to its value, not a slice of the expression text this
                // extent indexes into.
                ExprNode::Raw { .. } | ExprNode::CompiledWord { .. } => None,
            }
        }
        extent(self, 0)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn raw_expression_reads_share_selected_scalar_and_array_roots() {
        // Implementation contract: naming.expression.selected-reference-root
        // docs/design/analysis/name-resolution-proofs/expression-selected-reference-root.md
        let raw = ExprNode::Raw {
            text: "${scalar(open} + ${scalar(open)tail} + ${arr(key)}".to_owned(),
        };
        for style in [
            tcl_dialect::BracedVarStyle::FirstClose,
            tcl_dialect::BracedVarStyle::Tcl9Nesting,
        ] {
            let config = LexerConfig {
                braced_var: style,
                ..LexerConfig::default()
            };
            assert_eq!(
                raw.vars_with_config(config),
                ["scalar(open", "scalar(open)tail", "arr"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            );
            assert_eq!(
                raw.vars_element_qualified_with_config(config),
                ["scalar(open", "scalar(open)tail", "arr(key)"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            );
        }
        let joined = ExprNode::Raw {
            text: "${cash$name} + $x$tail".to_owned(),
        };
        assert_eq!(
            joined.vars_with_config(LexerConfig::default()),
            ["cash$name", "x", "tail"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
        assert_eq!(
            joined.vars_element_qualified_with_config(LexerConfig::default()),
            ["cash$name", "x", "tail"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
        let raw = ExprNode::Raw {
            text: "${a{b}c}".to_owned(),
        };
        let first = LexerConfig {
            braced_var: tcl_dialect::BracedVarStyle::FirstClose,
            ..LexerConfig::default()
        };
        assert_eq!(
            raw.vars_with_config(first),
            ["a{b".to_owned()].into_iter().collect()
        );
        assert_eq!(
            raw.vars_with_config(LexerConfig::default()),
            ["a{b}c".to_owned()].into_iter().collect()
        );
    }

    use super::*;

    #[test]
    fn literal_construction() {
        let node = ExprNode::Literal {
            text: "42".into(),
            start: 0,
            end: 2,
        };
        assert_eq!(render_expr(&node), "42");
    }

    #[test]
    fn var_construction_and_vars() {
        let node = ExprNode::Var {
            text: "$x".into(),
            name: "x".into(),
            start: 0,
            end: 2,
        };
        let vars = node.vars();
        assert_eq!(vars.len(), 1);
        assert!(vars.contains("x"));
    }

    #[test]
    fn original_variable_reference_separates_names_from_index_evaluation() {
        let jim = tcl_dialect::DialectProfile::projected_from_point(
            "jim",
            &[],
            "Jim",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
        );
        for profile in [tcl_dialect::DialectProfile::find("tcl8.6").unwrap(), &jim] {
            let config = LexerConfig::from_grammar(profile.grammar);
            for (text, expected_name, expected_index) in [
                ("${$b}", "$b", None),
                ("${a(k)}", "a(k)", None),
                ("$a($k)", "a", Some("$k")),
            ] {
                let node = ExprNode::Var {
                    text: text.to_owned(),
                    name: "base-label-decoy".to_owned(),
                    start: 0,
                    end: u32::try_from(text.len() - 1).unwrap(),
                };
                let reference = node.variable_reference(config).unwrap().unwrap();
                assert_eq!(reference.name, expected_name.as_bytes());
                assert_eq!(reference.index, expected_index.map(str::as_bytes));
            }
        }
    }

    #[test]
    fn empty_var_name_not_collected() {
        let node = ExprNode::Var {
            text: "$".into(),
            name: String::new(),
            start: 0,
            end: 1,
        };
        assert!(node.vars().is_empty());
    }

    #[test]
    fn binary_render() {
        let node = ExprNode::Binary {
            op: BinOp::Add,
            left: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 0,
                end: 1,
            }),
            right: Box::new(ExprNode::Literal {
                text: "2".into(),
                start: 4,
                end: 5,
            }),
        };
        assert_eq!(render_expr(&node), "1 + 2");
    }

    #[test]
    fn binary_precedence_parens() {
        // (1 + 2) * 3 — the addition must be parenthesised
        let add = ExprNode::Binary {
            op: BinOp::Add,
            left: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 0,
                end: 1,
            }),
            right: Box::new(ExprNode::Literal {
                text: "2".into(),
                start: 4,
                end: 5,
            }),
        };
        let mul = ExprNode::Binary {
            op: BinOp::Mul,
            left: Box::new(add),
            right: Box::new(ExprNode::Literal {
                text: "3".into(),
                start: 9,
                end: 10,
            }),
        };
        assert_eq!(render_expr(&mul), "(1 + 2) * 3");
    }

    #[test]
    fn right_assoc_pow() {
        // 2 ** 3 ** 4 → 2 ** 3 ** 4 (right-associative, no parens on right)
        let inner_pow = ExprNode::Binary {
            op: BinOp::Pow,
            left: Box::new(ExprNode::Literal {
                text: "3".into(),
                start: 5,
                end: 6,
            }),
            right: Box::new(ExprNode::Literal {
                text: "4".into(),
                start: 10,
                end: 11,
            }),
        };
        let outer_pow = ExprNode::Binary {
            op: BinOp::Pow,
            left: Box::new(ExprNode::Literal {
                text: "2".into(),
                start: 0,
                end: 1,
            }),
            right: Box::new(inner_pow),
        };
        assert_eq!(render_expr(&outer_pow), "2 ** 3 ** 4");
    }

    #[test]
    fn unary_render() {
        let node = ExprNode::Unary {
            op: UnaryOp::Neg,
            operand: Box::new(ExprNode::Literal {
                text: "5".into(),
                start: 1,
                end: 2,
            }),
        };
        assert_eq!(render_expr(&node), "-5");
    }

    #[test]
    fn unary_parens_for_binary_operand() {
        let add = ExprNode::Binary {
            op: BinOp::Add,
            left: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 0,
                end: 1,
            }),
            right: Box::new(ExprNode::Literal {
                text: "2".into(),
                start: 4,
                end: 5,
            }),
        };
        let neg = ExprNode::Unary {
            op: UnaryOp::Neg,
            operand: Box::new(add),
        };
        assert_eq!(render_expr(&neg), "-(1 + 2)");
    }

    #[test]
    fn word_not_has_space() {
        let node = ExprNode::Unary {
            op: UnaryOp::WordNot,
            operand: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 4,
                end: 5,
            }),
        };
        assert_eq!(render_expr(&node), "not 1");
    }

    #[test]
    fn ternary_render() {
        let node = ExprNode::Ternary {
            condition: Box::new(ExprNode::Var {
                text: "$x".into(),
                name: "x".into(),
                start: 0,
                end: 2,
            }),
            true_branch: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 5,
                end: 6,
            }),
            false_branch: Box::new(ExprNode::Literal {
                text: "0".into(),
                start: 9,
                end: 10,
            }),
        };
        assert_eq!(render_expr(&node), "$x ? 1 : 0");
    }

    #[test]
    fn call_render() {
        let node = ExprNode::Call {
            function: "max".into(),
            args: vec![
                ExprNode::Var {
                    text: "$a".into(),
                    name: "a".into(),
                    start: 4,
                    end: 6,
                },
                ExprNode::Var {
                    text: "$b".into(),
                    name: "b".into(),
                    start: 8,
                    end: 10,
                },
            ],
            start: 0,
            end: 11,
        };
        assert_eq!(render_expr(&node), "max($a, $b)");
    }

    #[test]
    fn raw_fallback() {
        let node = ExprNode::Raw {
            text: "some complex thing".into(),
        };
        assert_eq!(expr_text(&node), "some complex thing");
    }

    #[test]
    fn raw_node_collects_top_level_vars() {
        // A `switch -- $col` subject is preserved as Raw text; the
        // var scan must recover `$col` (and array / braced forms) so
        // W214 doesn't flag the parameter as unused.
        let node = ExprNode::Raw {
            text: "$col $arr(idx) ${ns::name}".into(),
        };
        let vars = node.vars();
        assert!(vars.contains("col"), "got {vars:?}");
        assert!(vars.contains("arr"), "got {vars:?}");
        assert!(vars.contains("ns::name"), "got {vars:?}");
    }

    #[test]
    fn raw_node_exact_config_uses_local_nested_coordinates() {
        let node = ExprNode::Raw {
            text: "$($col)".into(),
        };
        let config = LexerConfig {
            base_offset: 91,
            base_line: 7,
            base_col: 13,
            leading_bom: tcl_lexer::LeadingBom::Skip,
            ..LexerConfig::for_dialect("jim")
        };
        assert_eq!(
            node.vars_with_config(config),
            HashSet::from(["col".to_owned()])
        );
        assert_eq!(
            node.vars_element_qualified_with_config(config),
            HashSet::from(["col".to_owned()])
        );
    }

    #[test]
    fn raw_node_stops_at_command_substitution() {
        // Vars nested inside a command substitution belong to the SSA
        // layer, not the pure-AST scan — matching `Self::Command`.
        let node = ExprNode::Raw {
            text: "[incr counter]".into(),
        };
        assert!(node.vars().is_empty(), "got {:?}", node.vars());
    }

    #[test]
    fn vars_in_nested_expr() {
        // $x + sin($y) ? $z : 0
        let node = ExprNode::Ternary {
            condition: Box::new(ExprNode::Binary {
                op: BinOp::Add,
                left: Box::new(ExprNode::Var {
                    text: "$x".into(),
                    name: "x".into(),
                    start: 0,
                    end: 2,
                }),
                right: Box::new(ExprNode::Call {
                    function: "sin".into(),
                    args: vec![ExprNode::Var {
                        text: "$y".into(),
                        name: "y".into(),
                        start: 8,
                        end: 10,
                    }],
                    start: 4,
                    end: 11,
                }),
            }),
            true_branch: Box::new(ExprNode::Var {
                text: "$z".into(),
                name: "z".into(),
                start: 14,
                end: 16,
            }),
            false_branch: Box::new(ExprNode::Literal {
                text: "0".into(),
                start: 19,
                end: 20,
            }),
        };
        let vars = node.vars();
        assert_eq!(vars.len(), 3);
        assert!(vars.contains("x"));
        assert!(vars.contains("y"));
        assert!(vars.contains("z"));
    }

    #[test]
    fn command_node_stops_var_collection() {
        let node = ExprNode::Command {
            text: "[set x 1]".into(),
            start: 0,
            end: 9,
        };
        // At the AST level, command substitution is opaque.
        assert!(node.vars().is_empty());
    }

    #[test]
    fn binop_display() {
        assert_eq!(BinOp::Add.to_string(), "+");
        assert_eq!(BinOp::StrEq.to_string(), "eq");
        assert_eq!(BinOp::Contains.to_string(), "contains");
    }

    #[test]
    fn unaryop_display() {
        assert_eq!(UnaryOp::Neg.to_string(), "-");
        assert_eq!(UnaryOp::WordNot.to_string(), "not");
    }

    #[test]
    fn expr_text_renders_structured() {
        let node = ExprNode::Literal {
            text: "42".into(),
            start: 0,
            end: 2,
        };
        assert_eq!(expr_text(&node), "42");
    }

    #[test]
    fn clone_and_eq() {
        let a: ExprNode = ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        };
        let b = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn string_node() {
        let node = ExprNode::String {
            text: r#""hello""#.into(),
            start: 0,
            end: 7,
        };
        assert_eq!(render_expr(&node), r#""hello""#);
    }

    #[test]
    fn irules_binary_ops() {
        let node = ExprNode::Binary {
            op: BinOp::Contains,
            left: Box::new(ExprNode::Var {
                text: "$uri".into(),
                name: "uri".into(),
                start: 0,
                end: 4,
            }),
            right: Box::new(ExprNode::String {
                text: r#""admin""#.into(),
                start: 15,
                end: 22,
            }),
        };
        assert_eq!(render_expr(&node), r#"$uri contains "admin""#);
    }
}
