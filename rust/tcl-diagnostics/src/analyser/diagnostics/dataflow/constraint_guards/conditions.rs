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

//! What a guard's condition says of a variable: constraint lists, expressions and the registrations they name.

use super::super::super::helpers::bound_atoms;
use super::{Guards, Read, Role, Says, Uses, containers, identities, unbraced};
use std::borrow::Cow;
use std::rc::Rc;
use tcl_binding::existence_query::{ExistenceKind, QueryReading};
use tcl_expr::ast::{BinOp, ExprNode, UnaryOp, expr_text};
use tcl_registry::Traits;
use tcl_registry::clause_grammar::ClauseTiming;
use tcl_registry::facts::FactView as Registry;
use tcl_source::limits::{MAX_BRACKET_TEXT_DEPTH, MAX_EXPR_NODE_DEPTH};
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::word_rules::WordValueRules;
use tcl_values::expr::{FoldPolicy, constant_condition};

impl Guards<'_> {
    /// What the constraint expression `text` being `holds` says of `read`.
    pub(super) fn admits(&self, text: &str, holds: bool, read: &Read, at: u32, depth: u32) -> Says {
        let words = WordValueRules::of_profile(self.registry.profile()).split_list_tolerant(text);
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) || words.is_empty() {
            return Says::Nothing;
        }
        if words.iter().all(|name| is_constraint_name(name)) {
            let says: Vec<_> = words
                .iter()
                .map(|name| self.constraint(name, holds, read, at))
                .collect();
            return if holds {
                Says::all(&says)
            } else {
                Says::any(&says)
            };
        }
        let named = !text.contains(['$', '[']);
        let source = if named {
            Cow::Owned(constraint_values(text))
        } else {
            Cow::Borrowed(text)
        };
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(&source, self.registry.profile());
        let says = if named {
            // One tcltest cannot evaluate skips the test.
            (!matches!(expr, ExprNode::Raw { .. }))
                .then(|| {
                    self.condition(&expr, holds, 0, &|expr, holds| {
                        self.compares(expr, holds, read, at)
                    })
                })
                .flatten()
        } else {
            self.condition(&expr, holds, 0, &|expr, holds| {
                self.evaluates(&expr_text(expr), holds, read, at, depth)
            })
        };
        // What never admits a script says nothing against it.
        says.unwrap_or(Says::MayBeSet)
    }

    /// What `expr` being `holds` says, from what `operand` says of each part
    /// that is not a boolean operation. `None` where it is never so.
    pub(super) fn condition(
        &self,
        expr: &ExprNode,
        holds: bool,
        depth: u32,
        operand: &dyn Fn(&ExprNode, bool) -> Says,
    ) -> Option<Says> {
        if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            return Some(Says::MayBeSet);
        }
        let policy = FoldPolicy::from_registry(self.registry);
        let part = |expr: &ExprNode, holds| self.condition(expr, holds, depth + 1, operand);
        match expr {
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                operand: inner,
            } => return part(inner, !holds),
            ExprNode::Binary {
                op: op @ (BinOp::And | BinOp::WordAnd | BinOp::Or | BinOp::WordOr),
                left,
                right,
            } => {
                let sides = [part(left, holds), part(right, holds)];
                return if matches!(op, BinOp::Or | BinOp::WordOr) == holds {
                    let says: Vec<_> = sides.into_iter().flatten().collect();
                    (!says.is_empty()).then(|| Says::any(&says))
                } else {
                    let says: Option<Vec<_>> = sides.into_iter().collect();
                    says.map(|says| Says::all(&says))
                };
            }
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                let branches = [true_branch, false_branch];
                if let [Some(met), Some(unmet)] =
                    branches.map(|branch| constant_condition(branch, policy))
                    && met != unmet
                {
                    return part(condition, holds == met);
                }
            }
            _ => {}
        }
        (constant_condition(expr, policy) != Some(!holds)).then(|| operand(expr, holds))
    }

    /// What `expr`, over constraints' values, being `holds` says of `read`.
    fn compares(&self, expr: &ExprNode, holds: bool, read: &Read, at: u32) -> Says {
        let named = self.references(&expr_text(expr));
        let constraints: Vec<_> = named
            .iter()
            .filter_map(|(name, _)| constraint_of(name))
            .collect();
        if let (ExprNode::Var { .. }, [constraint]) = (expr, constraints.as_slice()) {
            return self.constraint(constraint, holds, read, at);
        }
        if let ExprNode::Binary {
            op: op @ (BinOp::Eq | BinOp::Ne),
            left,
            right,
        } = expr
            && let [first, second] = constraints.as_slice()
            && let numbers =
                [first, second].map(|name| name.starts_with(|c: char| c.is_ascii_digit()))
            && numbers[0] != numbers[1]
            && matches!(
                (&**left, &**right),
                (ExprNode::Var { .. }, ExprNode::Var { .. })
            )
        {
            // A number names a constraint too, one that does not hold.
            let constraint = if numbers[0] { second } else { first };
            return self.constraint(constraint, holds != (*op == BinOp::Eq), read, at);
        }
        let may = constraints.iter().any(|constraint| {
            [true, false]
                .into_iter()
                .any(|holds| self.constraint(constraint, holds, read, at) == Says::MayBeSet)
        });
        if may { Says::MayBeSet } else { Says::Nothing }
    }

    /// What the expression `text`, over anything, being `holds` says of `read`.
    pub(super) fn evaluates(
        &self,
        text: &str,
        holds: bool,
        read: &Read,
        at: u32,
        depth: u32,
    ) -> Says {
        let namespace = self.namespace_at(at);
        let about = !read.local || read.substituted;
        if about && self.proves_unset(text, holds, &read.names, at, &namespace) == Some(true) {
            return Says::Unset;
        }
        let mut uses = Uses::default();
        self.expression_uses(text, &namespace, at, 0, &mut uses);
        let at_use = if self.is_deferred(at) { u32::MAX } else { at };
        let held = Read {
            names: read.names.clone(),
            local: read.local,
            substituted: false,
        };
        // `-constraints $c` is guarded by whatever constraints `c` may name.
        for variable in &uses.names.clone() {
            for value in self.constraints_in(variable, at_use) {
                if self.admits(&value, holds, &held, at, depth + 1) == Says::MayBeSet {
                    return Says::MayBeSet;
                }
            }
        }
        let uses = Rc::new(uses);
        let concerned = if read.local && !about {
            // It is about the global of that name. If nothing sets that, the
            // test does not run.
            let unset = |name: &String| self.writers_before(name, u32::MAX).is_empty();
            read.names.iter().all(unset)
                && self
                    .closure(vec![(uses, at_use)], None)
                    .concern(&read.names)
        } else if read.local {
            self.frame_rests_on(vec![(uses, at)], self.procedure_at(at), read)
        } else {
            self.closure(vec![(uses, at_use)], None)
                .concern(&read.names)
        };
        if concerned {
            Says::MayBeSet
        } else {
            Says::Nothing
        }
    }

    /// What `constraint` holding (or, not `holds`, failing) says of `read`,
    /// from the registrations that may be in force at `at`.
    pub(super) fn constraint(&self, constraint: &str, holds: bool, read: &Read, at: u32) -> Says {
        let index = self.index();
        let deferred = self.is_deferred(at);
        let registrations = self.registrations(constraint, at, deferred);
        let element = containers(&read.names[0]).count() > 1;
        let destroyed = |after: u32| {
            !(deferred || read.local)
                && containers(&read.names[0])
                    .filter_map(|name| index.by_variable.get(name))
                    .flatten()
                    .any(|&id| {
                        let definer = &index.definers[id];
                        (definer.role == Role::Destroyer
                            || (definer.role == Role::Reducer && element))
                            && definer.is_sure()
                            && (after..at).contains(&definer.start())
                    })
        };
        let procedure = read.local.then(|| self.procedure_at(at)).flatten();
        let says: Vec<_> = registrations
            .iter()
            .map(|&(id, value)| {
                let definer = &index.definers[id];
                // One made elsewhere is not about a procedure's own variable.
                let about = !read.local
                    || (procedure.is_some() && index.procedure_of(definer.scope) == procedure);
                if destroyed(definer.start()) {
                    return Says::Nothing;
                }
                if let Some(value) = value {
                    match self.settled_truth(value, definer.start()) {
                        // A constraint that never holds admits no script.
                        Some(value) if definer.is_sure() => {
                            return if value == holds || registrations.len() > 1 {
                                Says::Nothing
                            } else {
                                Says::MayBeSet
                            };
                        }
                        _ => {}
                    }
                    if about
                        && self.proves_unset(value, holds, &read.names, at, &definer.namespace)
                            == Some(true)
                        && !index.dynamic.iter().any(|&(_, computed)| computed == id)
                    {
                        return Says::Unset;
                    }
                }
                let concerned = if read.local {
                    about && self.frame_rests_on(self.frame_uses(id), procedure, read)
                } else {
                    self.definer_rests_on(id).concern(&read.names)
                };
                if concerned {
                    Says::MayBeSet
                } else {
                    Says::Nothing
                }
            })
            .collect();
        if says.contains(&Says::MayBeSet) {
            Says::MayBeSet
        } else {
            Says::any(&says)
        }
    }

    /// Whether `value`, a command or an `expr` of a condition, being `holds`
    /// proves `name` unset. `None` where it says nothing of `name`.
    fn proves_unset(
        &self,
        value: &str,
        holds: bool,
        name: &[String],
        at: u32,
        namespace: &str,
    ) -> Option<bool> {
        let config = self.analyser.lexer_config();
        let text = self
            .bracketed_command(value)
            .and_then(|command| self.expression_of(&command, at))
            .unwrap_or_else(|| unbraced(value).to_owned());
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(&text, self.registry.profile());
        let queries = QueryReading::for_authored_text(self.registry, config);
        let mut atoms = Vec::new();
        bound_atoms(&expr, holds, &mut atoms, 0);
        atoms.into_iter().find_map(|(atom, bound)| {
            let divisor = self.divisor_of_caught(atom, at);
            let (atom, bound) = match &divisor {
                Some(divisor) => (divisor, !bound),
                None => (atom, bound),
            };
            let query = queries.in_expr(atom)?;
            let ExprNode::Command { text, .. } = atom else {
                return None;
            };
            let head = self.commands(text.strip_prefix('[')?.strip_suffix(']')?, 0);
            self.builtin(head.first()?.texts.first()?, at)?;
            let place = identities(&query.var, true, namespace).0;
            ((bound || query.kind == ExistenceKind::AnyVariable)
                && containers(&name[0]).any(|name| name == place))
            .then_some(!bound)
        })
    }

    /// The expression `command` evaluates, if all it does is evaluate one.
    fn expression_of(&self, command: &SegmentedCommand, at: u32) -> Option<String> {
        let [head, body] = command.texts.as_slice() else {
            return None;
        };
        self.builtin(head, at)?
            .traits
            .contains(Traits::EXPR_CONCATENATES_ARGS)
            .then(|| body.clone())
    }

    /// What `[catch {expr {1/$divisor}}]` divides by: the call is true where
    /// that is zero.
    fn divisor_of_caught(&self, atom: &ExprNode, at: u32) -> Option<ExprNode> {
        let command = self.bracketed_command(&expr_text(atom))?;
        let [head, script] = command.texts.as_slice() else {
            return None;
        };
        self.builtin(head, at)?;
        self.registry
            .clause_plan(head, &[script])?
            .clauses
            .iter()
            .any(|clause| clause.timing == ClauseTiming::Protected)
            .then_some(())?;
        let [inner] = self.commands(script, 0).try_into().ok()?;
        let text = self.expression_of(&inner, at)?;
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(&text, self.registry.profile());
        let ExprNode::Binary {
            op: BinOp::Div,
            left,
            right,
        } = expr
        else {
            return None;
        };
        // A float divides by zero without an error.
        matches!(&*left, ExprNode::Literal { text, .. }
            if text.bytes().all(|digit| digit.is_ascii_digit()))
        .then_some(*right)
    }
}

/// Whether evaluating an expression evaluates one of its operands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reached {
    Always,
    Maybe,
    Never,
}

/// The operands of an expression that are not operations, in the order they
/// are written.
pub(super) struct Operands<'e> {
    pub(super) found: Vec<(&'e ExprNode, Reached)>,
    policy: FoldPolicy,
    /// Some are missing: they are nested too deep.
    pub(super) too_deep: bool,
}

impl<'e> Operands<'e> {
    /// Those of `expr`, itself `reached`.
    pub(super) fn of(expr: &'e ExprNode, reached: Reached, registry: Registry<'_>) -> Self {
        let mut operands = Self {
            found: Vec::new(),
            policy: FoldPolicy::from_registry(registry),
            too_deep: false,
        };
        operands.visit(expr, reached, false, 0);
        operands
    }

    /// Answers the truth of `expr` if that is `wanted` and constant.
    fn visit(
        &mut self,
        expr: &'e ExprNode,
        reached: Reached,
        wanted: bool,
        depth: u32,
    ) -> Option<bool> {
        if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            self.too_deep = true;
            return None;
        }
        // An operand is evaluated if `chosen`, or perhaps if that is unknown.
        let given = |chosen: Option<bool>| match chosen {
            Some(true) => reached,
            Some(false) => Reached::Never,
            None if reached == Reached::Never => Reached::Never,
            None => Reached::Maybe,
        };
        let mut operand =
            |expr: &'e ExprNode, reached, wanted| self.visit(expr, reached, wanted, depth + 1);
        match expr {
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                operand: inner,
            } => return operand(inner, reached, wanted).map(|truth| !truth),
            ExprNode::Binary {
                op: op @ (BinOp::And | BinOp::WordAnd | BinOp::Or | BinOp::WordOr),
                left,
                right,
            } => {
                let settles = matches!(op, BinOp::Or | BinOp::WordOr);
                let left = operand(left, reached, true);
                let right = operand(right, given(left.map(|left| left != settles)), wanted);
                return left.and_then(|left| if left == settles { Some(left) } else { right });
            }
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                let met = operand(condition, reached, true);
                let yes = operand(true_branch, given(met), wanted);
                let no = operand(false_branch, given(met.map(|met| !met)), wanted);
                return met.and_then(|met| if met { yes } else { no });
            }
            ExprNode::Binary { left, right, .. } => {
                operand(left, reached, false);
                operand(right, reached, false);
            }
            ExprNode::Unary { operand: inner, .. } => {
                operand(inner, reached, false);
            }
            ExprNode::Call { args, .. } => {
                for arg in args {
                    operand(arg, reached, false);
                }
            }
            _ => self.found.push((expr, reached)),
        }
        wanted
            .then(|| constant_condition(expr, self.policy))
            .flatten()
    }
}

/// The variable tcltest holds the constraint `name` in.
const CONSTRAINT_VALUES: &str = "testConstraints";

/// `text` as tcltest evaluates it: each word in it the value of a constraint.
fn constraint_values(text: &str) -> String {
    let in_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
    let mut source = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(in_name) {
        let (before, from) = rest.split_at(start);
        let (name, after) = from.split_at(from.find(|c| !in_name(c)).unwrap_or(from.len()));
        source.extend([before, "$", CONSTRAINT_VALUES, "(", name, ")"]);
        rest = after;
    }
    source + rest
}

/// The constraint whose value the variable `name` is.
fn constraint_of(name: &str) -> Option<&str> {
    name.strip_prefix(CONSTRAINT_VALUES)?
        .strip_prefix('(')?
        .strip_suffix(')')
}

pub(super) fn is_constraint_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(is_constraint_char)
}

pub(super) fn is_constraint_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | ':' | '.')
}
