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

//! The selected C substitution compiler shares actual native word emission.

use super::{CodegenCtx, Op, Operand};
use std::{collections::HashMap, rc::Rc};
use tcl_runtime_api::{
    CompileError,
    native_substitution::{NativeSubstitutionCompilationEntry, NativeSubstitutionTarget},
};

/// Compile a C substitution target to bytecode under `entry`'s interpreter
/// snapshot, with the same native word emission as a script.
pub fn compile(
    target: NativeSubstitutionTarget<'_>,
    profile: &'static tcl_dialect::DialectProfile,
    entry: NativeSubstitutionCompilationEntry<'_>,
    registry: tcl_registry::facts::FactView<'_>,
) -> Result<tcl_bytecode::ModuleAsm, CompileError> {
    let snapshot = entry.snapshot();
    if target.source.channel() != tcl_lexer::SourceChannel::NativeValue
        || snapshot.profile != profile.cache_key()
        || snapshot
            .namespaces
            .iter()
            .filter(|row| row.token == snapshot.current_namespace && &row.path == target.namespace)
            .count()
            != 1
    {
        return Err(CompileError::Unsupported(
            "substitution target entry correspondence".into(),
        ));
    }
    let config = tcl_binding::command_binding::native_entry_config(
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        Some(snapshot),
    );
    let policy = tcl_native_model::TemplateParseErrors::for_dialect(
        tcl_native_model::InvocationDialect::of_point(
            snapshot
                .execution_point
                .ok_or_else(|| CompileError::Unsupported("substitution engine point".into()))?,
        ),
    )
    .ok_or_else(|| CompileError::Unsupported("substitution variable grammar".into()))?;
    let end = u32::try_from(target.source.len())
        .map_err(|_| CompileError::Unsupported("substitution source extent".into()))?;
    let arena = Rc::new(
        tcl_lexer::ExecutablePartArena::decompose_template(
            target.source.clone(),
            tcl_lexer::Span::new(0, end),
            entry.flags().lexer_flags(),
            config,
            policy.variable_syntax(),
        )
        .map_err(|error| {
            CompileError::Unsupported(format!("substitution template ownership: {error:?}"))
        })?,
    );
    let mut ctx = CodegenCtx::new(false, &[], registry);
    ctx.native_entry = Some(snapshot);
    ctx.ingress_lexer_config = Some(config);
    ctx.source_string_protocol = snapshot.source_string_protocol;
    ctx.compiled_variable_protocol = snapshot.compiled_variable_protocol;
    ctx.invocation_dialect =
        tcl_binding::command_binding::native_entry_options(snapshot).logical_invocation_dialect();
    ctx.dialect = Some(profile);
    ctx.expr_grammar = Some(config.grammar_over(profile.grammar));
    ctx.escapes = config.escapes;
    ctx.braced_var = config.braced_var;
    ctx.set_source_image(target.source.clone());
    ctx.set_resolution_namespace_path(target.namespace.clone());
    ctx.lvt
        .set_native_protocol(snapshot.compiled_variable_protocol);
    if let Some(layout) = &snapshot.compiled_local_layout {
        ctx.lvt = tcl_bytecode::LocalVarTable::from_native_slot_names(&layout.names);
        ctx.lvt
            .set_native_protocol(snapshot.compiled_variable_protocol);
        ctx.borrowed_local_layout = Some(layout.clone());
    }
    ctx.emit_substitution(&arena);
    ctx.emit(Op::DONE, vec![]);
    super::layout::optimise_jumps(&mut ctx.instructions, &ctx.label_positions, 5);
    ctx.widen_operands();
    let labels = super::layout::resolve_layout(&mut ctx.instructions, &ctx.label_positions);
    let mut function = ctx.into_function_asm("<subst>".into());
    function.labels = labels;
    function
        .validate_native_compilation_entry()
        .map_err(CompileError::NativeCompilationAdmission)?;
    let mut asm = tcl_bytecode::ModuleAsm {
        profile,
        source: target.source.clone(),
        source_namespace: target.namespace.clone(),
        plain_command_dispatch: false,
        top_level_body: tcl_bytecode::FunctionAsm::default(),
        top_level: function,
        procedures: HashMap::new(),
        procedure_provenance: HashMap::new(),
        manifest: None,
    };
    asm.manifest = Some(std::sync::Arc::new(super::emitter::module_manifest(&asm)));
    Ok(asm)
}

impl CodegenCtx<'_> {
    /// Tcl 9.1's dispatch of an exceptional substitution's return code: an
    /// error is reraised, a break jumps back to the shared break target, a
    /// continue skips the substitution, and anything else (`return`) gives
    /// its result as the substitution's value.
    fn emit_substitution_table_dispatch(
        &mut self,
        version: tcl_dialect::TclVersion,
        break_target: &str,
        finish: &str,
    ) {
        let error = self.fresh_label("subst_error");
        let broken = self.fresh_label("subst_break");
        let continued = self.fresh_label("subst_continue");
        let other = self.fresh_label("subst_other");
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        let table = self.emit(Op::JUMP_TABLE_NUM, vec![Operand::Imm(0)]);
        self.instructions[table].native_switch_version = Some(version);
        self.instructions[table].native_switch_integers = Some(
            [
                (1, error.clone()),
                (3, broken.clone()),
                (4, continued.clone()),
            ]
            .into_iter()
            .collect(),
        );
        self.emit(Op::JUMP4, vec![Operand::Label(other.clone())]);
        self.place_label(&error);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::RETURN_STK, vec![]);
        self.place_label(&broken);
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::JUMP4, vec![Operand::Label(break_target.to_owned())]);
        self.place_label(&continued);
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::JUMP4, vec![Operand::Label(finish.to_owned())]);
        self.place_label(&other);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::END_CATCH, vec![]);
    }

    fn flush_substitution_fragments(&mut self, count: &mut usize) {
        while *count > 255 {
            self.emit(Op::STR_CONCAT1, vec![Operand::Imm(255)]);
            *count -= 254;
        }
        if *count > 1 {
            self.emit(
                Op::STR_CONCAT1,
                vec![Operand::Imm(
                    i32::try_from(*count).expect("bounded concatenation"),
                )],
            );
            *count = 1;
        }
    }

    pub(super) fn emit_substitution(&mut self, arena: &Rc<tcl_lexer::ExecutablePartArena>) {
        use tcl_lexer::ExecutablePart;
        let parts = arena.list(arena.root());
        let mut count = 0;
        if parts
            .first()
            .is_none_or(|part| !matches!(part.part, ExecutablePart::Text(_)))
        {
            self.push_lit_bytes_exact(b"");
            count = 1;
        }
        let done = self.fresh_label("subst_done");
        let table_version = self.target_version().filter(|version| {
            tcl_native_model::native_compiler_pass::native_subst_dispatches_through_jump_table(
                *version,
            )
        });
        let mut break_target = None;
        for (position, part) in parts.iter().enumerate() {
            let exceptional = match &part.part {
                ExecutablePart::Command { .. } => true,
                ExecutablePart::Variable {
                    index: Some(index), ..
                } => arena
                    .list(*index)
                    .iter()
                    .any(|child| matches!(child.part, ExecutablePart::Command { .. })),
                _ => false,
            };
            if !exceptional {
                self.emit_substitution_component(arena, position);
                count += 1;
                continue;
            }
            self.flush_substitution_fragments(&mut count);
            if table_version.is_some() && break_target.is_none() {
                // Every break jumps back here, to one jump to the end.
                let start = self.fresh_label("subst_start");
                let target = self.fresh_label("subst_break_target");
                self.emit(Op::JUMP4, vec![Operand::Label(start.clone())]);
                self.place_label(&target);
                self.emit(Op::JUMP4, vec![Operand::Label(done.clone())]);
                self.place_label(&start);
                break_target = Some(target);
            }
            let (begin, handler) = self.emit_catch_region_prologue(None, None);
            let saved_context = self.native_compilation;
            self.native_compilation = saved_context.with_inline_exception_range();
            self.emit_substitution_component(arena, position);
            self.native_compilation = saved_context;
            self.instructions[begin].catch_target = Some(handler.clone());
            self.catch_depth -= 1;
            self.emit(Op::END_CATCH, vec![]);
            let ok = self.fresh_label("subst_ok");
            let finish = self.fresh_label("subst_next");
            let returned = self.fresh_label("subst_return");
            let broken = self.fresh_label("subst_break");
            let continued = self.fresh_label("subst_continue");
            self.emit(Op::JUMP4, vec![Operand::Label(ok.clone())]);
            self.place_label(&handler);
            if let (Some(version), Some(target)) = (table_version, &break_target) {
                self.emit_substitution_table_dispatch(version, target, &finish);
                self.place_label(&ok);
                self.emit(Op::STR_CONCAT1, vec![Operand::Imm(2)]);
                self.place_label(&finish);
                count = 1;
                continue;
            }
            self.emit(Op::PUSH_RETURN_OPTS, vec![]);
            self.emit(Op::PUSH_RESULT, vec![]);
            self.emit(Op::PUSH_RETURN_CODE, vec![]);
            self.emit(Op::END_CATCH, vec![]);
            self.emit(Op::RETURN_CODE_BRANCH, vec![]);
            // Native branch slots have fixed two-byte width: error, return,
            // break, continue, other. Error's returnStk+nop is also two bytes.
            self.emit(Op::RETURN_STK, vec![]);
            self.emit(Op::NOP, vec![]);
            for target in [&returned, &broken, &continued, &returned] {
                self.emit(Op::JUMP1, vec![Operand::Label(target.clone())]);
            }
            self.place_label(&broken);
            self.emit(Op::POP, vec![]);
            self.emit(Op::POP, vec![]);
            self.emit(Op::JUMP4, vec![Operand::Label(done.clone())]);
            self.place_label(&continued);
            self.emit(Op::POP, vec![]);
            self.emit(Op::POP, vec![]);
            self.emit(Op::JUMP4, vec![Operand::Label(finish.clone())]);
            self.place_label(&returned);
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
            self.emit(Op::POP, vec![]);
            self.place_label(&ok);
            self.emit(Op::STR_CONCAT1, vec![Operand::Imm(2)]);
            self.place_label(&finish);
            count = 1;
        }
        self.flush_substitution_fragments(&mut count);
        self.place_label(&done);
    }
}
