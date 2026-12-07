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

//! Whole-frame effects on the existence rung: the places a statement, a terminator or a body run in this frame may define or destroy.

use super::Clobber;
use std::collections::{HashMap, HashSet};
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::Statement;
use tcl_expr::ast::ExprNode;
use tcl_lowering::ssa::{SsaFunction, Symbol};
use tcl_registry::facts::FactView;

/// Substitution effects shared by the statement and terminator scan of one
/// existence run. The registry and lexer config stay fixed during that scan.
pub(super) struct FrameClobberScan<'a> {
    registry: FactView<'a>,
    config: tcl_lexer::LexerConfig,
    by_depth: HashMap<u32, HashMap<String, BodyTouch>>,
    retained: usize,
}

impl<'a> FrameClobberScan<'a> {
    pub(super) fn new(registry: FactView<'a>, config: tcl_lexer::LexerConfig) -> Self {
        Self {
            registry,
            config,
            by_depth: HashMap::new(),
            retained: 0,
        }
    }

    /// The clobber one statement performs: every place for a barrier or a
    /// static-body `uplevel`, the computed-name facts its words raise, and the
    /// places a nested body it keeps inline may define or destroy.
    pub(super) fn statement_clobber(
        &mut self,
        statement: &Statement,
        ssa: &SsaFunction,
        (cfg, block, index): (&CfgFunction, BlockId, usize),
    ) -> Clobber {
        let mut clobber = Clobber::of_names(tcl_binding::dynamic_names::statement_barrier_for_cfg(
            statement,
            (cfg, block, index),
            self.registry,
            self.config,
        ));
        if matches!(
            statement,
            Statement::Barrier { .. } | Statement::UpFrame { .. }
        ) || tcl_lowering::ssa::is_unseen_call_marker(statement)
        {
            clobber.all = true;
            return clobber;
        }
        let mut touch = BodyTouch::default();
        for script in tcl_binding::ir_helpers::nested_bodies(statement) {
            touch.script(script, self, 0);
        }
        touch.statement_words(statement, self, 0);
        clobber.all |= touch.all;
        clobber.touched = touched_symbols(&touch.names, ssa);
        clobber
    }

    /// The clobber a block's terminator performs: the computed-name facts its
    /// condition or returned word raise, and the places a script body nested
    /// in one of its command substitutions may define or destroy.
    pub(super) fn terminator_clobber(
        &mut self,
        terminator: &Terminator,
        ssa: &SsaFunction,
        cfg: &CfgFunction,
    ) -> Clobber {
        let mut clobber =
            Clobber::of_names(tcl_binding::dynamic_names::terminator_barrier_for_cfg(
                terminator,
                cfg,
                self.registry,
                self.config,
            ));
        let mut touch = BodyTouch::default();
        match terminator {
            Terminator::Branch { condition, .. } => touch.expr(condition, self, 0),
            Terminator::Return { value, expr, .. } => {
                if let Some(value) = value {
                    touch.word(value, self, 0);
                }
                if let Some(expr) = expr {
                    touch.expr(expr, self, 0);
                }
            }
            // Complete records an already observed invocation in this block;
            // its operands and effects are accounted for by the original statement.
            Terminator::Goto { .. } | Terminator::Complete { .. } => {}
        }
        clobber.all |= touch.all;
        clobber.touched = touched_symbols(&touch.names, ssa);
        clobber
    }
}

/// The symbols of every place `named` holds: a place and the array it sits
/// in, and every element of an array touched whole.
fn touched_symbols(named: &HashSet<String>, ssa: &SsaFunction) -> Vec<Symbol> {
    if named.is_empty() {
        return Vec::new();
    }
    let bases: HashSet<&str> = named.iter().map(|name| place_base(name)).collect();
    ssa.var_names()
        .iter()
        .enumerate()
        .filter(|(_, name)| {
            named.contains(name.as_str())
                || bases.contains(name.as_str())
                || bases.contains(place_base(name))
        })
        .map(|(index, _)| Symbol(u32::try_from(index).unwrap_or(u32::MAX)))
        .collect()
}

/// What the script bodies a statement runs in this frame may define or
/// destroy: an inline nested body's (a non-lowered `switch`'s arms), and one
/// nested in a command substitution — `[catch {unset x}]`, `[eval {…}]`,
/// `[lmap v {1} {…}]` run their body here, so the rung clobbers every name
/// it defines or destroys (#2231's consequence). A
/// body lowers to the statements the IR builds for it and each is asked
/// what it defines ([`tcl_lowering::ssa::defs_of_with_registry`]); a barrier or an
/// up-frame among them, or text nested past the depth cap, touches every
/// place.
#[derive(Default)]
struct BodyTouch {
    /// The places the bodies define or destroy.
    names: HashSet<String>,
    /// Whether a body may touch any place.
    all: bool,
}

impl BodyTouch {
    /// Every statement of `script`, however nested: what it defines, and
    /// the substitutions its own words run.
    fn script(
        &mut self,
        script: &tcl_binding::command_binding::ir::Script,
        scan: &mut FrameClobberScan<'_>,
        depth: u32,
    ) {
        tcl_binding::command_binding::ir::for_each_statement(script, &mut |inner| {
            if matches!(inner, Statement::Barrier { .. } | Statement::UpFrame { .. }) {
                self.all = true;
            }
            self.names.extend(tcl_lowering::ssa::defs_of_with_registry(
                inner,
                Some(scan.registry),
            ));
            self.statement_words(inner, scan, depth);
        });
    }

    /// The command substitutions one statement's words run.
    fn statement_words(
        &mut self,
        statement: &Statement,
        scan: &mut FrameClobberScan<'_>,
        depth: u32,
    ) {
        match statement {
            Statement::Call { args, .. } | Statement::Barrier { args, .. } => {
                for arg in args {
                    self.word(arg, scan, depth);
                }
            }
            Statement::AssignConst { value, .. }
            | Statement::AssignValue { value, .. }
            | Statement::Switch { subject: value, .. } => {
                self.word(value, scan, depth);
            }
            Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } => {
                self.expr(expr, scan, depth);
            }
            Statement::Return { value, expr, .. } => {
                if let Some(value) = value {
                    self.word(value, scan, depth);
                }
                if let Some(expr) = expr {
                    self.expr(expr, scan, depth);
                }
            }
            _ => {}
        }
    }

    /// Every `[…]` in a word's spelling.
    fn word(&mut self, text: &str, scan: &mut FrameClobberScan<'_>, depth: u32) {
        for inner in tcl_binding::var_refs::command_subst_texts_with_config(text, scan.config) {
            self.substitution(&inner, scan, depth + 1);
        }
    }

    /// Every `[…]` in an expression.
    fn expr(&mut self, expr: &ExprNode, scan: &mut FrameClobberScan<'_>, depth: u32) {
        let mut commands = Vec::new();
        tcl_binding::ir_helpers::collect_expr_commands(expr, &mut commands);
        for text in &commands {
            let trimmed = text.trim();
            let inner = trimmed
                .strip_prefix('[')
                .and_then(|inner| inner.strip_suffix(']'))
                .unwrap_or(trimmed);
            self.substitution(inner, scan, depth + 1);
        }
    }

    /// One substitution's script: the bodies its commands run in this frame
    /// — never its own commands' definitions, which the statements the
    /// lowering places for a substitution already state — and the
    /// substitutions its words nest. A command the lowering keeps opaque
    /// (`[eval $script]`, `[dict with d {…}]`) may touch any place.
    fn substitution(&mut self, script: &str, scan: &mut FrameClobberScan<'_>, depth: u32) {
        const MAX_RETAINED: usize = 4096;
        if tcl_source::limits::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.all = true;
            return;
        }
        // A script with no braced or quoted word holds no body, and one with
        // no bracket nests no substitution.
        if !script.contains(['{', '"', '[']) {
            return;
        }
        if let Some(touched) = scan
            .by_depth
            .get(&depth)
            .and_then(|scripts| scripts.get(script))
        {
            self.extend(touched);
            return;
        }
        let touched = Self::substitution_touch(script, scan, depth);
        self.extend(&touched);
        if scan.retained >= MAX_RETAINED {
            scan.by_depth.clear();
            scan.retained = 0;
        }
        scan.by_depth
            .entry(depth)
            .or_default()
            .insert(script.to_owned(), touched);
        scan.retained += 1;
    }

    fn extend(&mut self, touched: &Self) {
        self.all |= touched.all;
        self.names.extend(touched.names.iter().cloned());
    }

    /// Kept out of line, with the lowered module boxed, so each nested
    /// substitution's stack frame stays small: the recursion reaches
    /// `MAX_BRACKET_TEXT_DEPTH` levels within `MIN_SOURCE_WALK_STACK`.
    #[inline(never)]
    fn substitution_touch(script: &str, scan: &mut FrameClobberScan<'_>, depth: u32) -> Self {
        let mut touch = Self::default();
        let module = lower_substitution(script, scan.registry, scan.config);
        for statement in &module.top_level.statements {
            if matches!(
                statement,
                Statement::Barrier { .. } | Statement::UpFrame { .. }
            ) {
                touch.all = true;
            }
            for body in tcl_binding::ir_helpers::nested_bodies(statement) {
                touch.script(body, scan, depth);
            }
            touch.statement_words(statement, scan, depth);
        }
        touch
    }
}

#[inline(never)]
fn lower_substitution(
    script: &str,
    registry: FactView<'_>,
    config: tcl_lexer::LexerConfig,
) -> Box<tcl_binding::command_binding::ir::Module> {
    Box::new(tcl_lowering::lowering::lower_to_ir_with_dialect(
        script,
        registry,
        config,
        registry.profile(),
    ))
}

/// The variable that holds the place `name`: the array for an element
/// `base(key)`, the name itself otherwise.
#[must_use]
pub fn place_base(name: &str) -> &str {
    tcl_syntax::naming::split_element_ref(name).map_or(name, |(base, _)| base)
}
