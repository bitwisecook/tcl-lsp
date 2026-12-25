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

//! A script of statements, its command-resolution namespace, the binding sites kept beside it and the statement visitors.

use crate::Facts;
use crate::command_tokens::CommandTokens;
use crate::statement::Statement;
use crate::with_structured_ir_stack;
use tcl_lexer::Span;

// IR node types
//
// IR node kinds are modelled as a flat enum with struct variants.
// Each variant carries a `Span` for position tracking, plus
// variant-specific fields.

/// Command-resolution context for an executable script root or nested body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExecutionNamespace {
    /// The selected frame's defining namespace is statically known.
    Exact(String),
    /// Retained native or reached source-allocation identity and exact geometry.
    SourceContext(tcl_names::namespace::SourceNamespaceKey),
    /// A receiver- or caller-selected namespace is known only at runtime.
    RuntimeSelected,
}

impl ExecutionNamespace {
    /// Construct an exact command-resolution namespace.
    #[must_use]
    pub fn exact(namespace: impl Into<String>) -> Self {
        Self::Exact(namespace.into())
    }

    /// Select an identity-aware lookup context without parsing a display name.
    #[must_use]
    pub fn for_head_context(
        &self,
        head: &str,
    ) -> Option<std::borrow::Cow<'_, tcl_names::namespace::SourceNamespaceKey>> {
        use tcl_names::namespace::SourceNamespaceKey;
        match self {
            Self::SourceContext(context) => Some(std::borrow::Cow::Borrowed(context)),
            Self::Exact(namespace) => Some(std::borrow::Cow::Owned(SourceNamespaceKey::authored(
                if tcl_syntax::naming::is_absolute(head) {
                    "::"
                } else {
                    namespace
                },
            ))),
            Self::RuntimeSelected if tcl_syntax::naming::is_absolute(head) => {
                Some(std::borrow::Cow::Owned(SourceNamespaceKey::authored("::")))
            }
            Self::RuntimeSelected => None,
        }
    }

    /// Use the original evaluated head with the same identity-aware selector.
    #[must_use]
    pub fn for_invocation_context<F: Facts>(
        &self,
        head: &str,
        tokens: Option<&CommandTokens<F>>,
    ) -> Option<std::borrow::Cow<'_, tcl_names::namespace::SourceNamespaceKey>> {
        let evaluated = tokens.and_then(|tokens| F::evaluated_command_word(&tokens.facts));
        self.for_head_context(evaluated.unwrap_or(head))
    }

    /// Select the lookup route from the captured evaluated head. A lowered
    /// implementation name does not replace an absolute original invocation.
    #[must_use]
    pub fn for_invocation<F: Facts>(
        &self,
        head: &str,
        tokens: Option<&CommandTokens<F>>,
    ) -> Option<&str> {
        let evaluated = tokens.and_then(|tokens| F::evaluated_command_word(&tokens.facts));
        self.for_head(evaluated.unwrap_or(head))
    }

    /// Resolve one command head. Absolute names remain exact even in a
    /// runtime-selected frame; relative names do not.
    #[must_use]
    pub fn for_head(&self, head: &str) -> Option<&str> {
        if matches!(self, Self::SourceContext(_)) {
            return None;
        }
        if tcl_syntax::naming::is_absolute(head) {
            Some("::")
        } else {
            match self {
                Self::Exact(namespace) => Some(namespace),
                Self::SourceContext(_) | Self::RuntimeSelected => None,
            }
        }
    }

    #[must_use]
    pub fn selected_frame(&self, absolute: bool, frame_shift: i32) -> Self {
        match (absolute, frame_shift) {
            (true, 0) => Self::exact("::"),
            (false, 0) => self.clone(),
            _ => Self::RuntimeSelected,
        }
    }
}

/// A script: a sequence of IR statements.
///
/// Using `Vec` rather than a tuple because scripts are built incrementally
/// during lowering.
#[derive(Debug, Eq, Default)]
pub struct Script<F: Facts> {
    /// Actual namespace owner for this retained executable body.
    pub namespace_context: Option<Box<tcl_names::namespace::SourceNamespaceKey>>,
    /// Exact evaluated source instance. Absence means no source mapping proof.
    pub executed_source: Option<std::sync::Arc<tcl_names::origin::ExecutedScriptSource>>,
    /// Binding's per-script records: function occurrences and expression
    /// preparations, and the chunk's native compilation verdicts.
    pub facts: F::Script,
    /// Statements in execution order.
    pub statements: Vec<Statement<F>>,
    /// Registry-resolved command heads consumed by typed lowering.
    ///
    /// Keeping these sites beside the script makes the dependency explicit in
    /// IR and lets CFG/codegen preserve it without re-parsing source fragments.
    pub command_binding_sites: CommandBindingSites<F>,
    /// Exact user-procedure definitions whose bodies were copied into this
    /// script by an executable inlining transform.
    pub procedure_binding_requirements: ProcedureBindingRequirements,
}

// A derived `Clone` or `PartialEq` of structured IR recurses several native
// frames per nesting level (`Script` -> `Vec<Statement>` -> `Statement` ->
// `IfClause` -> `Script`), which overflowed a 2 MiB thread at the
// structured-lowering depth cap. Each nested `Script` therefore continues on
// a fresh stack segment once a bounded number of levels share one stack.
impl<F: Facts> Clone for Script<F> {
    fn clone(&self) -> Self {
        with_structured_ir_stack(|| Self {
            namespace_context: self.namespace_context.clone(),
            facts: self.facts.clone(),
            executed_source: self.executed_source.clone(),
            statements: self.statements.clone(),
            command_binding_sites: self.command_binding_sites.clone(),
            procedure_binding_requirements: self.procedure_binding_requirements.clone(),
        })
    }
}

impl<F: Facts> PartialEq for Script<F> {
    fn eq(&self, other: &Self) -> bool {
        with_structured_ir_stack(|| {
            self.namespace_context == other.namespace_context
                && self.facts == other.facts
                && self.executed_source == other.executed_source
                && self.statements == other.statements
                && self.command_binding_sites == other.command_binding_sites
                && self.procedure_binding_requirements == other.procedure_binding_requirements
        })
    }
}

// Hashes exactly the fields `PartialEq` compares. A `Hasher` need not be
// `Send`, so this traversal stays on the caller's stack, as the derived
// implementation did.
impl<F: Facts> std::hash::Hash for Script<F> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.namespace_context.hash(state);
        self.facts.hash(state);
        self.executed_source.hash(state);
        self.statements.hash(state);
        self.command_binding_sites.hash(state);
        self.procedure_binding_requirements.hash(state);
    }
}

/// Compact storage for the uncommon typed-lowering dependency sidecar.
///
/// Most scripts contain no command whose head disappears during structured
/// lowering. A boxed slice omits `Vec`'s unused capacity word and avoids
/// inflating every recursively nested [`Script`] (and the [`Statement`]
/// variants which contain several of them).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct CommandBindingSites<F: Facts>(Box<[CommandBindingSite<F>]>);

impl<F: Facts> CommandBindingSites<F> {
    /// Iterate over the retained typed-lowering dependencies.
    pub fn iter(&self) -> impl Iterator<Item = &CommandBindingSite<F>> {
        self.0.iter()
    }

    /// Mutably iterate over the retained typed-lowering dependencies.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut CommandBindingSite<F>> {
        self.0.iter_mut()
    }

    /// Unanimous original carrier of one actual statement. A synthetic marker
    /// owns its explicit phase carrier; consumed runtime-command sites at the
    /// same wrapper span cannot donate or contradict that different phase.
    pub fn unanimous_statement_source_tokens<'a>(
        sites: impl IntoIterator<Item = &'a CommandBindingSite<F>>,
        statement: &'a Statement<F>,
    ) -> Option<&'a CommandTokens<F>> {
        if let Some(tokens) = statement.tokens()
            && tokens.synthetic.is_some()
        {
            return Some(tokens);
        }
        let mut candidates = statement.tokens().into_iter().chain(
            sites
                .into_iter()
                .filter(|site| site.span == statement.span())
                .filter_map(|site| site.source_tokens.as_deref()),
        );
        let first = candidates.next()?;
        candidates
            .all(|candidate| candidate == first)
            .then_some(first)
    }
}

/// Compact storage for user-procedure dependencies introduced by inlining.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ProcedureBindingRequirements(Box<[tcl_runtime_api::ProcedureBindingIdentity]>);

impl ProcedureBindingRequirements {
    /// Iterate over the exact user-procedure dependencies.
    pub fn iter(&self) -> impl Iterator<Item = &tcl_runtime_api::ProcedureBindingIdentity> {
        self.0.iter()
    }
}

impl From<Vec<tcl_runtime_api::ProcedureBindingIdentity>> for ProcedureBindingRequirements {
    fn from(requirements: Vec<tcl_runtime_api::ProcedureBindingIdentity>) -> Self {
        Self(requirements.into_boxed_slice())
    }
}

impl<F: Facts> From<Vec<CommandBindingSite<F>>> for CommandBindingSites<F> {
    fn from(sites: Vec<CommandBindingSite<F>>) -> Self {
        Self(sites.into_boxed_slice())
    }
}

/// One command dependency retained after typed lowering consumes its head.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommandBindingSite<F: Facts> {
    /// Exact source span of the complete owning Tcl command.
    pub span: Span,
    /// Source spelling and registry-resolved implementation identity.
    pub binding: tcl_runtime_api::CommandBindingIdentity,
    /// Namespace objects proved to exist at this exact dispatch site. `None`
    /// denotes a compatibility node with no source-state query.
    pub known_namespaces: Option<std::sync::Arc<[String]>>,
    /// Actual variable activation proved at this dispatch site.
    pub variable_frame: Option<tcl_names::variable::VariableExecutionFrame>,
    /// Complete shared variable binding snapshot, including aliases and generations.
    pub variable_context: Option<std::sync::Arc<F::VariableContext>>,
    /// Namespace cells allocated on every reaching path at this site.
    pub existing_namespace_cells: Option<tcl_names::variable::VariableCellSet>,
    /// Original source words and exact nested/read proofs consumed by typed IR.
    /// Generated dependencies have no source carrier and retain `None`.
    pub source_tokens: Option<Box<CommandTokens<F>>>,
    /// The invocation's words after the command, as far as a release's
    /// choice to compile the command depends on them.
    pub shape: tcl_registry::release_compilation::InvocationShape,
}

/// Whether a command's normal result contributes to its enclosing script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementResultUse {
    /// A later real command discards the preceding normal result.
    Discarded,
    /// The final command supplies the enclosing completion's result.
    EnclosingCompletion,
    /// The requested command or its source ownership is unavailable.
    Unknown,
}

impl<F: Facts> Script<F> {
    /// Prefer a retained namespace owner over a presentation-derived default.
    #[must_use]
    pub fn execution_namespace(&self, fallback: ExecutionNamespace) -> ExecutionNamespace {
        self.namespace_context.as_deref().map_or(fallback, |key| {
            ExecutionNamespace::SourceContext(key.clone())
        })
    }

    /// Original invocation carrier for a statement owned by this script.
    /// Typed lowering can move that carrier into a consumed binding site.
    /// Conflicting retained carriers or synthetic boundaries provide no answer.
    #[must_use]
    pub fn retained_source_tokens_for_statement<'a>(
        &'a self,
        statement: &'a Statement<F>,
    ) -> Option<&'a CommandTokens<F>> {
        if !self
            .statements
            .iter()
            .any(|candidate| std::ptr::eq(candidate, statement))
        {
            return None;
        }
        CommandBindingSites::unanimous_statement_source_tokens(
            self.command_binding_sites.iter(),
            statement,
        )
        .filter(|tokens| tokens.synthetic.is_none())
    }

    /// Every statement with the tokens
    /// [`Self::retained_source_tokens_for_statement`] gives it, for a walk
    /// that visits them all.
    pub fn statements_with_source_tokens(
        &self,
    ) -> impl Iterator<Item = (&Statement<F>, Option<&CommandTokens<F>>)> {
        let mut sites: std::collections::HashMap<Span, Vec<&CommandBindingSite<F>>> =
            std::collections::HashMap::new();
        for site in self.command_binding_sites.iter() {
            sites.entry(site.span).or_default().push(site);
        }
        self.statements.iter().map(move |statement| {
            let own = sites.get(&statement.span()).into_iter().flatten().copied();
            let tokens = CommandBindingSites::unanimous_statement_source_tokens(own, statement)
                .filter(|tokens| tokens.synthetic.is_none());
            (statement, tokens)
        })
    }

    /// Classify normal result use without confusing synthetic phase boundaries
    /// with real Tcl commands. Abrupt completion and effects remain separate.
    #[must_use]
    pub fn statement_result_use(&self, index: usize) -> StatementResultUse {
        let Some(statement) = self.statements.get(index) else {
            return StatementResultUse::Unknown;
        };
        if !self.is_authored_source() || statement.source_edit_span().is_none() {
            return StatementResultUse::Unknown;
        }
        if self.statements[index + 1..].iter().any(|statement| {
            statement.source_edit_span().is_some()
                && statement
                    .tokens()
                    .is_none_or(|tokens| tokens.synthetic.is_none())
        }) {
            StatementResultUse::Discarded
        } else {
            StatementResultUse::EnclosingCompletion
        }
    }

    /// Whether every byte belongs to an original authored source instance.
    #[must_use]
    pub fn is_authored_source(&self) -> bool {
        self.executed_source.as_ref().is_some_and(|source| {
            matches!(
                source.origin.kind(),
                tcl_names::origin::SourceOriginKind::Authored(_)
            )
        })
    }

    /// Whether this script and every retained child have authored mappings.
    /// Whole structured rewrites cannot insert a derived body's bytes by offset.
    #[must_use]
    pub fn is_fully_authored_source(&self) -> bool {
        let mut pending = vec![self];
        while let Some(script) = pending.pop() {
            if !script.is_authored_source() {
                return false;
            }
            for statement in &script.statements {
                pending.extend(statement.child_scripts());
            }
        }
        true
    }

    /// Project an edit only when this script has an authored source mapping.
    #[must_use]
    pub fn source_edit_span(&self, span: Span) -> Option<Span> {
        self.is_authored_source().then_some(span)
    }

    /// Create an empty script.
    #[must_use]
    pub fn new() -> Self {
        Self {
            statements: Vec::new(),
            command_binding_sites: CommandBindingSites::default(),
            procedure_binding_requirements: ProcedureBindingRequirements::default(),
            namespace_context: None,
            executed_source: None,
            facts: F::Script::default(),
        }
    }

    /// Create a script from a list of statements.
    #[must_use]
    pub fn from_statements(statements: Vec<Statement<F>>) -> Self {
        Self {
            statements,
            command_binding_sites: CommandBindingSites::default(),
            procedure_binding_requirements: ProcedureBindingRequirements::default(),
            namespace_context: None,
            executed_source: None,
            facts: F::Script::default(),
        }
    }

    /// Create a lowered script with explicit typed-lowering dependencies.
    #[must_use]
    pub fn from_lowered_parts(
        statements: Vec<Statement<F>>,
        command_binding_sites: Vec<CommandBindingSite<F>>,
    ) -> Self {
        Self {
            statements,
            command_binding_sites: command_binding_sites.into(),
            procedure_binding_requirements: ProcedureBindingRequirements::default(),
            namespace_context: None,
            executed_source: None,
            facts: F::Script::default(),
        }
    }

    /// Create transformed executable IR with both registry and user-procedure
    /// binding dependencies retained explicitly.
    #[must_use]
    pub fn from_transformed_parts(
        statements: Vec<Statement<F>>,
        command_binding_sites: Vec<CommandBindingSite<F>>,
        procedure_binding_requirements: Vec<tcl_runtime_api::ProcedureBindingIdentity>,
    ) -> Self {
        Self {
            statements,
            command_binding_sites: command_binding_sites.into(),
            procedure_binding_requirements: procedure_binding_requirements.into(),
            namespace_context: None,
            executed_source: None,
            facts: F::Script::default(),
        }
    }

    /// Whether every statement compiles to a single fall-through block — no
    /// branch, join, loop or unwinding `return`. That is the shape the inline
    /// collecting-`lmap` codegen needs: it strips the body's trailing `POP` and
    /// appends the result via one `LMAP_COLLECT` on the fall-through tail, so a
    /// branch or join (an `if`, `while`, `switch` or nested loop) or a `return`
    /// that unwinds past the collect point would drop or mis-gather results.
    /// Lowering keeps such a body's `lmap` on the runtime builtin, and a pass
    /// that rewrites a body afterwards must not give it one.
    #[must_use]
    pub fn is_straight_line(&self) -> bool {
        self.statements.iter().all(|statement| {
            matches!(
                statement,
                Statement::Call { .. }
                    | Statement::AssignConst { .. }
                    | Statement::AssignExpr { .. }
                    | Statement::AssignValue { .. }
                    | Statement::Incr { .. }
                    | Statement::ExprEval { .. }
                    | Statement::Barrier { .. }
            )
        })
    }
}

/// Depth cap for [`for_each_statement`]'s recursion over nested
/// `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch`/`uplevel` bodies.
/// Transitively bounded via `MAX_LOWER_NEST_DEPTH` (every
/// `Script` this crate hands to `for_each_statement` was built by
/// `tcl_lowering::lowering`, which already caps its own construction at 256 and
/// emits a `Statement::Barrier` past that point), capped here independently
/// for defence-in-depth and consistency with every other full-tree walker in
/// this crate (`tcl_source::limits::MAX_OPTIMISER_WALK_DEPTH`,
/// `codegen::structured::MAX_STRUCTURED_DEPTH`), since this is a `pub`
/// utility any future caller could hand a `Script` built some other way.
const MAX_FOR_EACH_STATEMENT_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// Recursively visit every statement in `script`, including nested bodies
/// (`if`/`for`/`while`/`foreach`/`catch`/`try`/`switch`), in source order.
/// Each statement is visited before its own nested bodies (pre-order): a
/// compound statement (`If`, `For`, …) is passed to `visit` once for itself,
/// then its nested scripts are walked in turn.
///
/// Shared traversal for whole-module / whole-body scans that need "every
/// statement anywhere in this script" without each re-deriving the same
/// nested-body match arms (e.g. `crate::var_observability::scan_module_global_names`).
///
/// Nesting past `MAX_FOR_EACH_STATEMENT_DEPTH` (256) is silently not
/// descended into — `visit` still runs for every statement up to and
/// including that depth, matching this function's existing "best-effort
/// scan" contract (callers already tolerate this visitor skipping statements
/// it cannot reach, e.g. inside opaque `Statement::Barrier`s).
pub fn for_each_statement<F: Facts>(script: &Script<F>, visit: &mut impl FnMut(&Statement<F>)) {
    for_each_statement_inner(script, visit, 0);
}

/// Visit every retained script, including nested bodies, without native-stack
/// recursion. The visitor may update metadata; it must retain the body tree.
pub fn for_each_script_mut<F: Facts>(
    script: &mut Script<F>,
    visit: &mut impl FnMut(&mut Script<F>),
) {
    let mut pending = vec![script];
    while let Some(script) = pending.pop() {
        visit(script);
        for statement in script.statements.iter_mut().rev() {
            pending.extend(statement.child_scripts_mut().into_iter().rev());
        }
    }
}

fn for_each_statement_inner<F: Facts>(
    script: &Script<F>,
    visit: &mut impl FnMut(&Statement<F>),
    depth: u32,
) {
    if MAX_FOR_EACH_STATEMENT_DEPTH.exceeded(depth) {
        return;
    }
    for stmt in &script.statements {
        visit(stmt);
        for body in stmt.child_scripts() {
            for_each_statement_inner(body, visit, depth + 1);
        }
    }
}
