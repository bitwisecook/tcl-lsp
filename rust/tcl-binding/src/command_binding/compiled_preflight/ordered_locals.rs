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

//! Ordered source compiler allocations, separate from physical frame layouts.

use super::{Arc, CommandAllocationSite, SourceExecutionContext};
use crate::command_binding::formal_topology::OriginalFormalTopology;
use tcl_core_types::NameBytes;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
};
use tcl_syntax::naming::{
    NativeCompiledVariableEnvironment, NativeCompiledVariableLookup, NativeCompiledVariableProtocol,
};

const MAX_SOURCE_COMPILER_LOCALS: usize = 4096;

/// A complete bounded traversal of one authentic procedure compilation.
/// Anonymous entries retain slot order. Named entries keep counted primary
/// bytes even when the selected compiler compares through an embedded NUL.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceCompilerLocalInventory {
    pub chunk: CommandAllocationSite,
    end: u32,
    pub config: tcl_lexer::LexerConfig,
    pub frame: tcl_names::variable::VariableExecutionFrame,
    pub compilation: NativeCompilationContext,
    pub protocol: NativeCompiledVariableProtocol,
    pub formals: SourceCompilerFormalOwner,
    pub locals: Vec<Option<NameBytes>>,
}

impl SourceCompilerLocalInventory {
    /// The compiled command site whose procedure compilation this is.
    #[inline]
    #[must_use]
    pub const fn chunk(&self) -> &CommandAllocationSite {
        &self.chunk
    }

    /// The lexer configuration the compilation read its source under.
    #[inline]
    #[must_use]
    pub const fn config(&self) -> tcl_lexer::LexerConfig {
        self.config
    }

    /// The variable frame the compilation ran in.
    #[inline]
    #[must_use]
    pub const fn frame(&self) -> &tcl_names::variable::VariableExecutionFrame {
        &self.frame
    }

    /// The native compilation context of the traversal.
    #[inline]
    #[must_use]
    pub const fn compilation(&self) -> NativeCompilationContext {
        self.compilation
    }

    /// The compiled-variable protocol the locals were named under.
    #[inline]
    #[must_use]
    pub const fn protocol(&self) -> NativeCompiledVariableProtocol {
        self.protocol
    }

    /// The owner of the formal parameters that open the local table.
    #[inline]
    #[must_use]
    pub const fn formals(&self) -> &SourceCompilerFormalOwner {
        &self.formals
    }

    /// The compiled locals in slot order; an anonymous slot is `None`.
    #[inline]
    #[must_use]
    pub fn locals(&self) -> &[Option<NameBytes>] {
        &self.locals
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SourceCompilerFormalOwner {
    Authored(Arc<OriginalFormalTopology>),
    Native(Arc<crate::command_binding::OriginalNativeCompilerFormalScope>),
}
impl SourceCompilerFormalOwner {
    fn is_live(&self) -> bool {
        match self {
            Self::Authored(_) => true,
            Self::Native(scope) => scope.is_live(),
        }
    }
    fn owns_source(
        &self,
        site: &CommandAllocationSite,
        frame: &tcl_names::variable::VariableExecutionFrame,
        config: tcl_lexer::LexerConfig,
    ) -> bool {
        match self {
            Self::Authored(_) => true,
            Self::Native(scope) => scope.owns_source(site, frame, config),
        }
    }
}

impl SourceCompilerLocalInventory {
    pub(super) fn at_entry(
        chunk: CommandAllocationSite,
        length: usize,
        state: &crate::command_binding::ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<Self> {
        if context.compilation().mode != NativeCompilationMode::BytecodeObject
            || context.compilation().frame != NativeCompilationFrame::ProcedureCode
            || state.variable_frame != *context.frame
        {
            return None;
        }
        let formals =
            if let Some(original) = state.source_variables.original_formal_topology.as_ref() {
                let original = Arc::clone(original);
                if original.original_input().source_image() != chunk.source.source_image()
                    || original.original_input().lexer_config() != context.config
                    || original.parameters().len() > MAX_SOURCE_COMPILER_LOCALS
                {
                    return None;
                }
                SourceCompilerFormalOwner::Authored(original)
            } else {
                SourceCompilerFormalOwner::Native(Arc::clone(
                    state
                        .source_variables
                        .original_native_compiler_formals
                        .as_ref()?,
                ))
            };
        let options = crate::command_binding::SourceAnalysisOptions {
            native_entry: state.baseline.native_entry.as_deref(),
            invocation_dialect: state.baseline.dialect,
            compiled_variable_provider: state.baseline.compiled_variable_provider,
            ..Default::default()
        };
        let protocol = options.compiled_variable_protocol()?;
        protocol
            .supports_environment(NativeCompiledVariableEnvironment::DeclareProcedure)
            .then_some(())?;
        let locals = match &formals {
            SourceCompilerFormalOwner::Authored(original) => original
                .parameters()
                .iter()
                .map(|formal| Some(NameBytes::from(formal.name.as_slice())))
                .collect(),
            SourceCompilerFormalOwner::Native(scope) => scope
                .parameters_for_entry(&chunk, length, state, context, protocol)?
                .iter()
                .cloned()
                .map(Some)
                .collect(),
        };
        Some(Self {
            end: chunk.offset.checked_add(u32::try_from(length).ok()?)?,
            chunk,
            config: context.config,
            frame: context.frame.clone(),
            compilation: context.compilation(),
            protocol,
            formals,
            locals,
        })
    }

    /// Preserve only already-issued Native slots for a complete arithmetic
    /// program. This issues no new local, runtime read, value or effect fact.
    #[must_use]
    pub fn retains_existing_expression(
        &self,
        program: &tcl_registry::native_expression_program::NativeExpressionProgram,
        site: &CommandAllocationSite,
        config: tcl_lexer::LexerConfig,
        frame: &tcl_names::variable::VariableExecutionFrame,
        compilation: NativeCompilationContext,
    ) -> bool {
        use tcl_registry::native_expression_program::NativeExpressionTree;
        use tcl_syntax::expr::parser::NativeExprSyntax;
        use tcl_syntax::expr::{BinOp, ExprNode};
        use tcl_syntax::naming::{NativeCompiledVariableAuthority, NativeCompiledVariableRecipe};
        if !matches!(
            (self.protocol.recipe(), program.context.native_syntax),
            (NativeCompiledVariableRecipe::C(version), NativeExprSyntax::Tcl(parsed))
                if version == parsed
                    && matches!(version, tcl_dialect::TclVersion::V8_6 | tcl_dialect::TclVersion::V9_0)
        ) {
            return false;
        }
        if self.protocol.authority() != NativeCompiledVariableAuthority::Native
            || !matches!(self.formals, SourceCompilerFormalOwner::Native(_))
            || !self.owns(site, config, frame, compilation, self.protocol)
            || self
                .chunk
                .source
                .source_image()
                .bytes()
                .get(program.span.as_range())
                != Some(program.source.as_slice())
        {
            return false;
        }
        let NativeExpressionTree::Parsed(tree) = &program.tree else {
            return false;
        };
        let mut pending = vec![tree];
        while let Some(node) = pending.pop() {
            match node {
                ExprNode::Var { text, name, .. }
                    if text.strip_prefix(b"$") == Some(name.as_slice())
                        && self.protocol.substitution_lookup(
                            name,
                            true,
                            NativeCompiledVariableEnvironment::DeclareProcedure,
                        ) == NativeCompiledVariableLookup::CreateLocal
                        && self.primary_for(name, compilation).is_some() => {}
                ExprNode::Binary {
                    op: BinOp::Add | BinOp::Sub | BinOp::Mul,
                    left,
                    right,
                } => {
                    pending.push(right);
                    pending.push(left);
                }
                _ => return false,
            }
        }
        true
    }

    pub(super) fn declare(&mut self, name: Option<&[u8]>) -> bool {
        if let Some(name) = name
            && self.locals.iter().flatten().any(|existing| {
                self.protocol
                    .compiled_local_names_equal(existing.as_bytes(), name)
            })
        {
            return true;
        }
        if self.locals.len() >= MAX_SOURCE_COMPILER_LOCALS {
            return false;
        }
        self.locals.push(name.map(NameBytes::from));
        true
    }

    pub(super) fn command_name(&mut self, name: &[u8]) -> bool {
        let lookup = self
            .protocol
            .command_lookup(name, NativeCompiledVariableEnvironment::DeclareProcedure);
        lookup != NativeCompiledVariableLookup::CreateLocal || self.declare(Some(name))
    }

    pub(super) fn substitution_name(&mut self, name: &[u8], separate_index: bool) -> bool {
        let lookup = self.protocol.substitution_lookup(
            name,
            !separate_index,
            NativeCompiledVariableEnvironment::DeclareProcedure,
        );
        lookup != NativeCompiledVariableLookup::CreateLocal || self.declare(Some(name))
    }

    /// Match the retained source owner before exposing its first compiler
    /// primary. Runtime local-cache comparison and physical layouts differ.
    #[must_use]
    pub fn owns(
        &self,
        site: &CommandAllocationSite,
        config: tcl_lexer::LexerConfig,
        frame: &tcl_names::variable::VariableExecutionFrame,
        compilation: NativeCompilationContext,
        protocol: NativeCompiledVariableProtocol,
    ) -> bool {
        site.source == self.chunk.source
            && self.chunk.offset <= site.offset
            && site.offset < self.end
            && config == self.config
            && frame == &self.frame
            && protocol == self.protocol
            && compilation.mode == self.compilation.mode
            && compilation.frame == self.compilation.frame
            && self.formals.owns_source(site, frame, config)
    }

    /// The first counted compiler entry, with the selected engine comparison.
    /// Only the small-index prefix is exposed; larger slots require the
    /// selected instruction's independent large-index fallback recipe.
    #[must_use]
    pub fn primary_for(
        &self,
        requested: &[u8],
        compilation: NativeCompilationContext,
    ) -> Option<&NameBytes> {
        (self.formals.is_live()
            && compilation.mode == self.compilation.mode
            && compilation.frame == self.compilation.frame)
            .then_some(())?;
        let (slot, primary) = self.locals.iter().enumerate().find_map(|(slot, local)| {
            let local = local.as_ref()?;
            self.protocol
                .compiled_local_names_equal(local.as_bytes(), requested)
                .then_some((slot, local))
        })?;
        // This common facade does not select a particular instruction's large
        // local-index fallback. The small prefix has no such ambiguity.
        u8::try_from(slot).is_ok().then_some(primary)
    }
}
