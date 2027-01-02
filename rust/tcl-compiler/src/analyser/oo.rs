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

//! `TclOO` class / method body parsing + unknown-proc detection.
//!
//! Walks the body of an ``oo::class create Name { ... }`` or
//! ``oo::define Name { ... }`` block (and a snit type's or an itcl class's)
//! and populates the [`super::types::ClassDef`] fields: the full field set
//! (``constructors``, ``destructor``, ``variables``,
//! ``properties``, ``filters``, ``exports``, ``unexports``) plus
//! [`Analyser::extract_unknown_proc_info`] — the W123 gating
//! analysis for user-defined ``unknown`` procs.
//!
//! Every member statement is read through its registry row
//! (`DefinitionBodyGrammar::member_row`) and lands by its effect and the side
//! its receiver resolves to, never by its keyword (`member_landing`):
//!
//! - a callable — in the table `MethodKind::from_effect` names: an instance
//!   method in ``ClassDef::methods``, a type-object one in
//!   ``ClassDef::class_methods``, a constructor appended to
//!   ``ClassDef::constructors`` under its synthetic `<keyword>` name, a
//!   destructor in ``ClassDef::destructor``; snit's option handlers and
//!   `typeconstructor` among the methods of their side; snit's namespace
//!   `proc` through the ordinary proc handling;
//! - a forward — ``methods`` with ``kind = "forward"``;
//! - per-instance state — folds into ``ClassDef::variables`` through the
//!   registry slot spec (``-append`` with dedup for `TclOO`'s `variable`);
//! - a relation — the superclass and mixin slots (default ``-set``) and each
//!   side's filter slot (default ``-append``, duplicates kept);
//! - a retraction or visibility word — the members it names, on its side;
//! - flag-keyed accessors (``property NAME ?-get BODY? ?-set BODY? ?-kind
//!   K?``) — a [`super::types::PropertyDef`] per name;
//! - a definition-time script (``initialise`` / ``initialize``) — its body is
//!   walked in a class-keyed scope for variable tracking.

use tcl_dialect::model::SurfaceQuery;
use tcl_dialect::model::surface_admits;
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::arg_role::ArgRole;
use tcl_registry::commands::tcl::{
    TclOoPropertyKind, TclOoPropertyOption, resolve_tcloo_property_kind,
    resolve_tcloo_property_option,
};
use tcl_registry::definer::{
    CallableRole, DefinitionBodyGrammar, InitTiming, MemberCurrentNamespace, MemberEffect,
    MemberKind, MemberReceiver, MemberRefKind, MemberRow, MemberSpec, MemberVisibility,
    RelationSlot, StateScope, TclOoDefinitionSide, WrapperShift,
};
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::{CommandRegistry, InvocationArguments, InvocationWord, Traits};
use tcl_syntax::word_rules::WordValueRules;

use super::diagnostics::helpers::has_substitution;
use super::scope::scope_at_mut;
use super::state::Analyser;
use super::types::{
    ClassDef, DefinitionAbort, DefinitionAbortKind, MemberSide, MethodDef, PropertyDef,
    RenamedMember, Scope, ScopeKind, UnknownProcInfo,
};
use super::utils::{param_name_spans_for_token, parse_param_list};
use crate::ir::{MethodKind, Module, Statement, SwitchMode};
use crate::signature_scan::types::ParamDef;

/// The names by which a user handler conventionally keeps the original
/// `unknown` it displaced (`rename unknown _original_unknown`).
///
/// The saved name is *chosen by the script author*, so no registry can know
/// it — only
/// the convention can be recognised.  The handler's own spellings are **not**
/// here; they come from [`tcl_registry::Traits::UNRESOLVED_COMMAND_HANDLER`]
/// via [`chains_original_unknown`], which is how `analyser::handlers` and
/// `unit_scope` already answer the same question.
const SAVED_ORIGINAL_HANDLER_NAMES: &[&str] =
    &["_original_unknown", "_orig_unknown", "original_unknown"];

/// Whether a call to `command` from inside a user `unknown` body chains to
/// the interpreter's original unresolved-command handler.
///
/// True for a saved-handler name ([`SAVED_ORIGINAL_HANDLER_NAMES`]) and for
/// every spelling of the registry's own handler — bare, `::`-rooted, and the
/// Tcl library's `tcl::` form, the same three-way match
/// `Analyser::defines_global_unresolved_handler` uses.  The old list named
/// the `tcl::` pair by hand and omitted `unknown` / `::unknown` entirely, so
/// a handler that chained through the plain spelling read as self-contained
/// and every unresolved command in the file collected a spurious W123.
fn chains_original_unknown(registry: &CommandRegistry, command: &str) -> bool {
    let bare = command.strip_prefix("::").unwrap_or(command);
    if SAVED_ORIGINAL_HANDLER_NAMES.contains(&bare) {
        return true;
    }
    let mut carriers = registry.commands_with_trait(Traits::UNRESOLVED_COMMAND_HANDLER);
    carriers.sort_unstable();
    carriers
        .iter()
        .any(|name| bare == *name || bare.strip_prefix("tcl::") == Some(*name))
}

/// Whether a call to `command` shells out to an external process — the
/// registry's [`Traits::UNSAFE`] paired with a
/// [`SideEffectTarget::Process`] effect, as `exec` declares them.
///
/// Replaces `command == "exec"`, which missed the `::exec` spelling and every
/// other process-spawning command a dialect might declare.
fn spawns_process(registry: &CommandRegistry, command: &str) -> bool {
    registry.get(command).is_some_and(|spec| {
        spec.traits.contains(Traits::UNSAFE)
            && spec
                .side_effects
                .iter()
                .any(|effect| effect.target == SideEffectTarget::Process)
    })
}

/// Whether a call to `command` pulls further script into the interpreter —
/// the registry's [`Traits::LOADS_EXTERNAL_UNIT`].
///
/// `auto_load` carries it, and so do `source`, `load`, `package require`, and
/// `auto_import`: each can define the very command the handler was invoked
/// for, so each makes the handler's resolvable set unknowable in exactly the
/// same way the hardcoded `command == "auto_load"` recognised for one of them.
fn loads_external_unit(registry: &CommandRegistry, command: &str) -> bool {
    registry
        .get(command)
        .is_some_and(|spec| spec.traits.contains(Traits::LOADS_EXTERNAL_UNIT))
}

/// Implicit variable snit injects into `typemethod` / `typeconstructor` bodies.
///
/// The instance-body implicits (`self` / `selfns` / `type` / `options`) come
/// from the definer's registry grammar (`implicit_vars`); this is only the
/// narrower *type*-body subset, which the flat grammar list doesn't
/// distinguish — a `typemethod` body sees `type` but not `self`.
const SNIT_TYPE_IMPLICIT: &[&str] = &["type"];

/// A definer's grammar plus the class being populated and where its members
/// live — bundled so the snit / itcl member dispatch + extraction helpers stay
/// under the argument limit.  Shared by both families (the extraction is
/// grammar-driven; only the per-family dispatch differs).
struct ClassBodyCtx<'a> {
    grammar: &'static DefinitionBodyGrammar,
    class_def: &'a mut ClassDef,
    class_qualified: &'a str,
    scope_path: &'a [usize],
}

/// A body-bearing member ready to extract: its grammar spec (argument layout),
/// the table its row lands in, and the synthetic name for the nameless forms.
/// Bundled to keep [`Analyser::extract_class_member`] under the argument limit.
struct MemberForm<'a> {
    member: &'a MemberSpec,
    kind: MethodKind,
    label: &'a str,
    /// The member's declared visibility — its row's: the family's name rule
    /// (every snit and itcl member is exported), or the visibility an itcl
    /// access modifier's shift declares.
    visibility: &'a str,
}

/// The snit definer being parsed.  Which implicit variables its member
/// bodies see — including the widget-only `win` / `hull` pair — comes from
/// the grammar's own `implicit_vars` (`snit::widget` / `widgetadaptor` carry
/// `SNIT_WIDGET_GRAMMAR`), so no consumer matches the definer's name suffix.
struct SnitDefiner {
    grammar: &'static DefinitionBodyGrammar,
}

/// Whether `member` declares variables by name: a
/// [`MemberEffect::StateDeclaration`] whose words name them — every argument
/// (`TclOO`'s `variable a b c`) or its [`ArgRole::VarWrite`] word (snit's
/// `variable` / `typevariable` / `component` / `typecomponent`, itcl's
/// `variable` / `common`). snit's `option` declares state but names an option,
/// not a variable, so it is not one. A callable that binds a value variable
/// (snit 1.x `onconfigure`) is a body, not a declaration.
fn declares_variables(member: &MemberSpec) -> bool {
    matches!(member.effect, MemberEffect::StateDeclaration { .. })
        && (member.all_args_var || member.indices_for(ArgRole::VarWrite).next().is_some())
}

/// Map each declared instance-variable name in `known` to the span of its
/// declaration name-token, scanning the class-body `cmds`.  Used to anchor a
/// seeded object variable's `definition_span` at its `variable v` declaration
/// instead of the whole method body — a whole-body span would let a
/// variable rename overwrite the entire method.  Only names already present in
/// `known` (the authoritative `ClassDef::variables` list) are recorded, so a
/// non-name argument of a declaration member can never be mistaken for a
/// variable; the first declaration of a name wins.
fn collect_var_decl_spans(
    (source, config): (&str, tcl_lexer::LexerConfig),
    grammar: &DefinitionBodyGrammar,
    cmds: &[crate::segmenter::SegmentedCommand],
    known: &[String],
) -> std::collections::HashMap<String, Span> {
    let mut out: std::collections::HashMap<String, Span> = std::collections::HashMap::new();
    if known.is_empty() {
        return out;
    }
    let known_set: std::collections::HashSet<&str> = known.iter().map(String::as_str).collect();
    for cmd in cmds.iter().filter(|cmd| !cmd.is_partial) {
        let members = expand_wrapper_block_members(source, grammar, &cmd.texts, &cmd.argv, config);
        if let Some(members) = &members {
            for member in members {
                record_var_decl_spans(grammar, (&member.texts, &member.argv), &known_set, &mut out);
            }
        } else {
            record_var_decl_spans(grammar, (&cmd.texts, &cmd.argv), &known_set, &mut out);
        }
    }
    out
}

/// [`collect_var_decl_spans`] for one member statement.
fn record_var_decl_spans(
    grammar: &DefinitionBodyGrammar,
    (texts, argv): (&[String], &[Token]),
    known: &std::collections::HashSet<&str>,
    out: &mut std::collections::HashMap<String, Span>,
) {
    // A statement is a variable declaration when its row declares the
    // instances' state and its member names variables — the same answer
    // the class fold gives it, so the span map and `ClassDef::variables`
    // cannot disagree.  Gating additionally on `known` below means a
    // stray non-declaration match cannot leak.
    let Some(statement) = MemberStatement::read(grammar, texts, argv, None) else {
        return;
    };
    if !declares_variables(statement.member) || statement.row.receiver != MemberReceiver::Instance {
        return;
    }
    let member = statement.member;
    let words = statement.args();
    for (index, (text, tok)) in words.iter().zip(statement.arg_tokens()).enumerate() {
        if !member.all_args_var
            && !member
                .indices_for_call_in(words, None, ArgRole::VarWrite)
                .any(|name| name == index)
        {
            continue;
        }
        let base = crate::naming::normalise_var_name(text);
        if known.contains(base) {
            out.entry(base.to_string()).or_insert(tok.span);
        }
    }
}

/// Strip a leading member wrapper (a registry [`MemberKind::Wrapper`] — itcl's
/// `public` / `protected` / `private` access modifiers, `TclOO`'s `self`) from a
/// member call, returning the effective member keyword and its argument texts
/// and tokens (the words *after* the keyword).  Returns `None` for an empty
/// command or a bare wrapper with no inner member keyword (a wrapper's bare
/// script-block form, `self { … }`, has no inner member).
fn unwrap_wrapper_member<'a>(
    grammar: &DefinitionBodyGrammar,
    texts: &'a [String],
    argv: &'a [Token],
) -> Option<(&'a str, &'a [String], &'a [Token])> {
    let (first, rest_texts) = texts.split_first()?;
    let rest_toks = argv.get(1..).unwrap_or(&[]);
    if grammar
        .member(first)
        .is_some_and(|m| m.kind == MemberKind::Wrapper)
    {
        // `<modifier> <member> args…` — the inner member follows.
        let (inner, inner_texts) = rest_texts.split_first()?;
        let inner_toks = rest_toks.get(1..).unwrap_or(&[]);
        Some((inner.as_str(), inner_texts, inner_toks))
    } else {
        Some((first.as_str(), rest_texts, rest_toks))
    }
}

/// The words of one definition-body member statement as the registry reads
/// them: a braced word, or one with no substitution, is the literal it spells;
/// anything else is a computed word ([`has_substitution`], the boundary this
/// walker's other static-word checks draw).
pub(super) fn member_statement_words<'t>(
    texts: &'t [String],
    argv: &[Token],
) -> Vec<InvocationWord<'t>> {
    texts
        .iter()
        .enumerate()
        .map(|(index, text)| match argv.get(index) {
            Some(tok) if tok.kind == TokenType::Str || !has_substitution(text, tok) => {
                InvocationWord::Literal(text)
            }
            Some(_) => InvocationWord::Dynamic,
            None => InvocationWord::Opaque,
        })
        .collect()
}

/// One definition-body member statement read through its registry
/// [`MemberRow`]: the row, the member spec at its keyword (the wrapped
/// member's own for a wrapper's prefix form), and the statement's words.
struct MemberStatement<'a> {
    grammar: &'a DefinitionBodyGrammar,
    row: MemberRow,
    member: &'static MemberSpec,
    texts: &'a [String],
    argv: &'a [Token],
}

impl<'a> MemberStatement<'a> {
    /// The statement `texts` / `argv` spell, read under `dialect`; `None`
    /// when the registry cannot read it — an unknown or computed keyword, a
    /// wrapper around nothing it recognises, a recognised option word the
    /// dialect lacks, or a computed word where an optional one may stand.
    fn read(
        grammar: &'a DefinitionBodyGrammar,
        texts: &'a [String],
        argv: &'a [Token],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<Self> {
        let words = member_statement_words(texts, argv);
        let row = grammar.member_row(0, InvocationArguments::structured(&words), dialect)?;
        let member = grammar.member(texts.get(row.keyword_index)?)?;
        Some(Self {
            grammar,
            row,
            member,
            texts,
            argv,
        })
    }

    /// The member keyword as written.
    fn keyword(&self) -> &'a str {
        &self.texts[self.row.keyword_index]
    }

    /// The member keyword's token.
    fn keyword_token(&self) -> Option<Token> {
        self.argv.get(self.row.keyword_index).copied()
    }

    /// The words after the member keyword.
    fn args(&self) -> &'a [String] {
        self.texts.get(self.row.keyword_index + 1..).unwrap_or(&[])
    }

    /// The tokens of [`Self::args`], word for word.
    fn arg_tokens(&self) -> &'a [Token] {
        self.argv.get(self.row.keyword_index + 1..).unwrap_or(&[])
    }

    /// Where the row lands in the class model.
    fn landing(&self) -> MemberLanding {
        member_landing(self.grammar, self.member, &self.row)
    }

    /// What the wrappers written before the member keyword do to it,
    /// innermost first ([`WrapperShift::within`]) — the shift the row's
    /// receiver and visibility already include.
    fn shift(&self) -> WrapperShift {
        self.texts[..self.row.keyword_index]
            .iter()
            .fold(WrapperShift::NONE, |outer, word| {
                self.grammar
                    .member(word)
                    .and_then(|wrapper| wrapper.wrapper_shift)
                    .map_or(outer, |inner| inner.within(outer))
            })
    }

    /// The visibility a declared member is recorded with.
    ///
    /// A literal name takes the row's answer — its option word, then its
    /// wrapper, then the family's name rule. A computed name is still recorded
    /// under its written spelling (the class outline shows `${m}`), so the
    /// same three steps read that spelling: `${m}` fails `TclOO`'s `[a-z]*`
    /// rule, and is unexported unless its option word or wrapper says
    /// otherwise.
    fn recorded_visibility(&self, written_name: &str, dialect: Option<SurfaceQuery<'_>>) -> String {
        let named = matches!(
            self.row.effect,
            MemberEffect::Callable {
                name_slot: Some(_),
                ..
            } | MemberEffect::Forward { .. }
        );
        if self.row.name.is_some() || !named {
            return self.row.visibility.as_str().to_string();
        }
        let fallback = self.shift().visibility.map_or_else(
            || default_visibility(self.grammar, written_name),
            |visibility| visibility.as_str().to_string(),
        );
        declared_member_visibility(self.member, self.args(), fallback, dialect)
    }
}

/// Where one member row lands in the class model — the one `match` on
/// [`MemberEffect`] the `TclOO` fold and the snit and itcl body walkers share,
/// so no walker routes a member by its keyword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemberLanding {
    /// A body recorded as a [`MethodDef`] in the table this kind names.
    Method(MethodKind),
    /// A procedure in the definition's own namespace (snit's `proc`): an
    /// ordinary proc, not a member.
    Procedure,
    /// A definition-time script no member table models (`TclOO`'s
    /// `initialise`, walked as the class's own init script, and a wrapper's
    /// block form, whose members are read one by one).
    InitScript,
    /// A forwarded method.
    Forward,
    /// Declared state.
    State(StateScope),
    /// A contribution to an ancestry or interposition slot.
    Relation(RelationSlot),
    /// Removes the members it names.
    Retraction,
    /// Changes the visibility of the members it names.
    Visibility,
    /// Flag-keyed accessor declarations (`property … ?-get …? ?-set …?`),
    /// until they are `Callable` rows of their own.
    Accessors,
    /// Configures the definition and records nothing.
    Nothing,
}

/// Where `row` — a statement of `member` under `grammar` — lands.
///
/// A callable lands in the table [`MethodKind::from_effect`] names; an
/// option's read or write handler opens no method frame of its own (the IR
/// lifts none), but the class model keeps its body, under its synthetic
/// `<keyword -option>` label, on the side that holds the option. A script run
/// once at definition is a class-side body when the family runs member bodies
/// in the defined entity's own namespace
/// ([`MemberCurrentNamespace::DefinedEntity`]: snit's `typeconstructor` is the
/// proc `${type}::Snit_typeconstructor`, run with `type` bound); under
/// `TclOO`'s runtime-receiver policy it runs in the class object's own
/// namespace, and the walker reads it as the class's init script.
fn member_landing(
    grammar: &DefinitionBodyGrammar,
    member: &MemberSpec,
    row: &MemberRow,
) -> MemberLanding {
    match row.effect {
        MemberEffect::Callable {
            role: CallableRole::Procedure,
            ..
        } => MemberLanding::Procedure,
        MemberEffect::Callable {
            role: CallableRole::Accessor | CallableRole::Mutator,
            ..
        } => MemberLanding::Method(side_kind(row.receiver)),
        MemberEffect::Callable { role, .. } => MethodKind::from_effect(role, row.receiver)
            .map_or(MemberLanding::Nothing, MemberLanding::Method),
        MemberEffect::InitScript {
            timing: InitTiming::AtDefinition,
            ..
        } if member.kind == MemberKind::Flat
            && grammar.member_current_namespace() == MemberCurrentNamespace::DefinedEntity =>
        {
            MemberLanding::Method(side_kind(row.receiver))
        }
        MemberEffect::InitScript { .. } => MemberLanding::InitScript,
        MemberEffect::Forward { .. } => MemberLanding::Forward,
        MemberEffect::StateDeclaration { scope } => MemberLanding::State(scope),
        MemberEffect::Relation { slot } => MemberLanding::Relation(slot),
        MemberEffect::Retraction => MemberLanding::Retraction,
        MemberEffect::Visibility => MemberLanding::Visibility,
        MemberEffect::Configuration if member.kind == MemberKind::FlagKeyed => {
            MemberLanding::Accessors
        }
        MemberEffect::Configuration => MemberLanding::Nothing,
    }
}

/// The method table a body with no lifecycle role of its own lands in: the
/// class object's for a type-object row, the instances' otherwise.
const fn side_kind(receiver: MemberReceiver) -> MethodKind {
    match receiver {
        MemberReceiver::TypeObject => MethodKind::ClassMethod,
        MemberReceiver::Instance | MemberReceiver::Both => MethodKind::Method,
    }
}

/// The method table a row's resolved receiver names, or `None` for a row on
/// both sides at once, which no member table models.
const fn member_side(receiver: MemberReceiver) -> Option<MemberSide> {
    match receiver {
        MemberReceiver::Instance => Some(MemberSide::Instance),
        MemberReceiver::TypeObject => Some(MemberSide::ClassObject),
        MemberReceiver::Both => None,
    }
}

/// File a recorded member under the table its kind names.
fn record_method(class_def: &mut ClassDef, kind: MethodKind, md: MethodDef) {
    match kind {
        MethodKind::Method => {
            class_def.methods.insert(md.name.clone(), md);
        }
        MethodKind::ClassMethod => {
            class_def.class_methods.insert(md.name.clone(), md);
        }
        MethodKind::Constructor => class_def.constructors.push(md),
        MethodKind::Destructor => class_def.destructor = Some(md),
    }
}

/// Give each member that one of `cmds` declares the comment above it, or the
/// one that opens its body.
fn document_members(class_def: &mut ClassDef, cmds: &[crate::segmenter::SegmentedCommand]) {
    let members = class_def
        .methods
        .values_mut()
        .chain(class_def.class_methods.values_mut())
        .chain(&mut class_def.constructors)
        .chain(&mut class_def.destructor)
        .filter(|member| member.doc.is_empty());
    for member in members {
        let at = member.body_span.start();
        let following = cmds.partition_point(|cmd| cmd.span.start() <= at);
        let Some(cmd) = cmds[..following].last() else {
            continue;
        };
        let Some(word) = cmd.argv.iter().position(|word| word.span.start() == at) else {
            continue;
        };
        member.doc = cmd
            .preceding_comment
            .clone()
            .filter(|comment| !comment.is_empty())
            .unwrap_or_else(|| super::utils::extract_body_docstring(&cmd.texts[word]));
    }
}

/// The `(var_idx, list_idx, body_idx)` post-head argument positions of a
/// registry-declared "var/list pairs then a trailing body" loop command
/// (`foreach`/`lmap`), when it has **exactly one** var/list pair — the only
/// shape [`Analyser::record_loop_installed_members`] can read a member name
/// off of. `None` for anything else: no [`tcl_registry::Traits::LOOP_LIST_HEADER`]
/// trait, no single matching [`tcl_registry::repeated::RepeatedArgLayout`],
/// or more (or fewer) than one pair — a multi-list `foreach` has no single
/// variable a member's name word could unambiguously mean.
fn loop_installer_pair(
    spec: &tcl_registry::CommandSpec,
    post_head: usize,
) -> Option<(usize, usize, usize)> {
    if !spec.traits.contains(tcl_registry::Traits::LOOP_LIST_HEADER) {
        return None;
    }
    let [layout] = spec.repeated_args else {
        return None;
    };
    if layout.role != ArgRole::LoopVarList || layout.stride != 2 || layout.exclude_trailing != 1 {
        return None;
    }
    let var_indices = layout.indices(post_head);
    let &[var_idx] = var_indices.as_slice() else {
        return None;
    };
    Some((var_idx, var_idx + 1, post_head - 1))
}

/// Split a loop's literal list word into `(element, absolute source span)`
/// pairs, or `None` when the word is not literal (a single brace/quote/bare
/// token with no substitutions — same predicate the parameter-list literal
/// check uses) or fails to parse as a Tcl list.
fn literal_loop_elements(
    list_word: &str,
    list_tok: Token,
    list_single_token: bool,
) -> Option<Vec<(String, Span)>> {
    if !crate::signature_scan::params::param_word_is_literal(list_tok.kind, list_single_token) {
        return None;
    }
    let list_content_start = list_tok.span.start() + u32::from(list_tok.content_offset);
    let mut members = Vec::new();
    let mut pos = 0usize;
    loop {
        match tcl_syntax::list::find_element(list_word, pos) {
            Ok(Some(el)) => {
                let raw = &list_word[el.value.clone()];
                let value = if el.literal {
                    raw.to_string()
                } else {
                    tcl_lexer::backslash_subst(raw).into_owned()
                };
                let span = Span::new(
                    list_content_start + u32::try_from(el.value.start).unwrap_or(0),
                    list_content_start + u32::try_from(el.value.end).unwrap_or(0),
                );
                members.push((value, span));
                pos = el.next;
            }
            Ok(None) => break,
            // A malformed list is left exactly as opaque — no partial guess.
            Err(_) => return None,
        }
    }
    if members.is_empty() {
        None
    } else {
        Some(members)
    }
}

/// Whether a loop's body is exactly one member declaration (per `grammar`,
/// under any `self`/`private` wrapper) that names itself with exactly a
/// reference to the loop variable `var_name` — `foreach`'s installer idiom.
/// Returns the member's `(kind, body_span)` on a match; `None` for anything
/// else (more than one statement, a fixed name, a name built from more than
/// the bare variable, a member that is no method on either side) — left
/// exactly as opaque as before, not a partial guess.
fn loop_installed_member_shape(
    grammar: &DefinitionBodyGrammar,
    body_word: &str,
    body_content_start: u32,
    lexer_config: tcl_lexer::LexerConfig,
    dialect: Option<SurfaceQuery<'_>>,
    var_name: &str,
) -> Option<(MethodKind, Span)> {
    let inner_cmds = crate::segmenter::segment_commands_with_offset_and_config(
        body_word,
        body_content_start,
        lexer_config,
    );
    let mut real_cmds = inner_cmds
        .iter()
        .filter(|c| !c.is_partial && !c.argv.is_empty());
    let inner = real_cmds.next()?;
    if real_cmds.next().is_some() {
        return None; // more than one statement — not the simple installer shape
    }
    let statement = MemberStatement::read(grammar, &inner.texts, &inner.argv, dialect)?;
    let MemberLanding::Method(kind @ (MethodKind::Method | MethodKind::ClassMethod)) =
        statement.landing()
    else {
        return None;
    };
    let (member, inner_texts, inner_argv) =
        (statement.member, statement.args(), statement.arg_tokens());
    let name_idx = member
        .indices_for_call_in(inner_texts, dialect, ArgRole::Name)
        .next()?;
    let name_word = inner_texts.get(name_idx)?;
    if crate::static_loops::simple_var_ref_with_config(name_word, lexer_config).as_deref()
        != Some(var_name)
    {
        return None;
    }
    let body_idx = member
        .indices_for_call_in(inner_texts, dialect, ArgRole::Body)
        .next()?;
    let body_span = inner_argv.get(body_idx).map_or(inner.span, |t| t.span);
    Some((kind, body_span))
}

/// The synthetic name for a nameless member (one with no [`ArgRole::Name`]):
/// `<keyword>`, with a leading roleless option word (snit 1.x
/// `onconfigure`/`oncget`'s `-option`) appended when present so the two
/// option handlers for the same keyword stay distinct (`<onconfigure -foo>` vs
/// `<onconfigure -bar>`).  Unused for named members.
fn member_label(member: &MemberSpec, keyword: &str, args: &[String]) -> String {
    let role_at_zero = member.arg_roles.iter().any(|(i, _)| *i == 0);
    if !role_at_zero && let Some(opt) = args.first() {
        return format!("<{keyword} {opt}>");
    }
    format!("<{keyword}>")
}

/// The words of one member declaration, their tokens, and whether all words
/// are known.
type MemberCall<'a> = (&'a [String], &'a [Token], bool);

impl Analyser {
    /// Walk the body of a ``oo::class create`` / ``oo::define``
    /// block, populating `class_def` from each subcommand.
    ///
    /// The body is re-segmented via
    /// [`crate::segmenter::segment_commands_with_offset`] (no
    /// recovery — recovery is top-level only).  Dynamic bodies
    /// (non-`Str` tokens) skip the walk because they can't be
    /// statically re-segmented.
    /// Whether the command `cmd_name` is *unavailable* in the active dialect —
    /// its registry spec is dialect-gated and the document's dialect falls
    /// outside the gate.  Used to suppress member-level dialect diagnostics
    /// when the enclosing definer (`oo::configurable`, itself 9.0+) is already
    /// flagged: one diagnostic for the version-only construct, not a cascade.
    pub(super) fn command_dialect_disabled(&self, cmd_name: &str) -> bool {
        self.registry
            .as_deref()
            .and_then(|r| r.get(cmd_name))
            .is_some_and(|spec| !self.analysis_context().context().spec_available(spec))
    }

    /// Whether the definition-body member `subcmd` is available in the active
    /// dialect.  A member with no dialect restriction (the common case) and an
    /// unknown member (handled elsewhere, not gated here) both count as
    /// available; a version-gated member — `classmethod`, `private`,
    /// `initialise` / `initialize`, `definitionnamespace`, `property`, all
    /// 9.0+ — is available only when the document's dialect intersects its
    /// set.  An unrecognised dialect never restricts.
    fn oo_member_available(&self, grammar: &DefinitionBodyGrammar, subcmd: &str) -> bool {
        let Some(member) = grammar.member(subcmd) else {
            return true;
        };
        match member.surface {
            None => true,
            Some(allowed) => surface_admits(
                allowed,
                Some(&self.analysis_context().context().authoring_query()),
            ),
        }
    }

    /// Emit W002 for a definition-body member the active dialect's grammar
    /// does not have.
    ///
    /// Shared by the three call shapes a member can take — inside a
    /// metaclass's `create` body, inside an `oo::define Cls { … }` block
    /// (both via [`Self::parse_oo_definition_body`]), and the single-command
    /// `oo::define Cls classmethod …` form (via
    /// [`Self::handle_oo_define_command`]) — so all three report the same way
    /// rather than only the bodies being checked.
    ///
    /// Reports **without** dropping the member: the walk still records it,
    /// so go-to-definition, references, rename, document symbols, and code
    /// lenses keep working on the code the user actually wrote.  That
    /// matches the whole-command W002 ([`Self::emit_w002_disabled_command`]),
    /// which likewise reports a dialect-unavailable command while the
    /// analyser goes on modelling the call.  Erasing the member instead
    /// would answer "this needs Tcl 9.0" by silently breaking every editor
    /// feature over it.
    ///
    /// `definer_disabled` bypasses the gate: when the enclosing definer is
    /// itself unavailable (`oo::configurable` under 8.6) its own diagnostic
    /// already covers the construct, and a member word must never cascade
    /// into a second report.
    pub(super) fn emit_w002_oo_member_disabled(
        &mut self,
        grammar: &DefinitionBodyGrammar,
        subcmd: &str,
        tok: Token,
        definer_disabled: bool,
    ) {
        if definer_disabled || self.oo_member_available(grammar, subcmd) {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                tcl_core_types::DiagCode::W002,
                tok.span,
                format!(
                    "'{subcmd}' is disabled in the active dialect profile ('{}')",
                    self.dialect()
                ),
                super::types::Severity::Warning,
            ));
    }

    /// Emit W002 for a recognised optional member argument that exists in the
    /// grammar but is unavailable in this document's selected dialect.
    ///
    /// Unlike a whole-member gate, this preserves Tcl 8.6's ordinary
    /// `method NAME PARAMS BODY` layout while declining a Tcl 9 visibility
    /// flag in that same member. The option vocabulary and position remain in
    /// [`MemberSpec`]; this is only the generic diagnostic presentation.
    pub(super) fn emit_w002_oo_member_option_disabled(
        &mut self,
        member: &MemberSpec,
        args: &[String],
        arg_tokens: &[Token],
        definer_disabled: bool,
    ) -> bool {
        if definer_disabled {
            return false;
        }
        let Some(option) = member.unavailable_option_for(
            args,
            Some(self.analysis_context().context().authoring_query()),
        ) else {
            return false;
        };
        let Some(position) = member.optional_argument.map(|optional| optional.position) else {
            return false;
        };
        let Some(tok) = arg_tokens.get(usize::from(position)) else {
            return false;
        };
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                tcl_core_types::DiagCode::W002,
                tok.span,
                format!(
                    "'{}' is disabled in the active dialect profile ('{}')",
                    option.value,
                    self.dialect()
                ),
                super::types::Severity::Warning,
            ));
        true
    }

    /// Record the command references a definition-body member names as
    /// arguments, driven entirely by the member's registry grammar — never by a
    /// member keyword the walker recognises.  Two grammar facts name a command:
    ///
    /// * `all_args_ref == Some(MemberRefKind::Class)` — every argument names a
    ///   class (`superclass A B`, `mixin ?-append? M …`).  A class is a command
    ///   in `TclOO`, so each is a command reference resolved in the class's
    ///   namespace.
    /// * an [`ArgRole::CommandName`] argument position — one argument names a
    ///   command (`forward NAME TARGET …`: the delegated command's name).
    ///
    /// Both flow through the ordinary invocation machinery, so find-references,
    /// go-to-definition, rename, and call-hierarchy reach the named class /
    /// command across files exactly as a direct call does.  A
    /// `MemberRefKind::Method` member names methods of *this* class rather than
    /// commands, so the method-reference machinery handles it, not this path.  A
    /// dynamic word (`superclass $base`) names no static command and is skipped.
    /// Whether one command of a definition body installs members this walk
    /// cannot read, making the class's recorded member tables a lower bound
    /// ([`super::types::ClassDef::member_set_incomplete`]).
    ///
    /// Two shapes qualify, neither matched by keyword:
    ///
    /// * a **member** word whose declaration is supplied dynamically — a
    ///   `{*}` expansion that survived [`splice_static_member_expansions`]
    ///   (only a braced literal splices statically), or a computed word in
    ///   one of the member's own declaring roles (`method $m …`). Tcl
    ///   resolves both at definition time, so the members are real; the
    ///   analyser simply cannot name them.
    /// * a **non-member** word that either has no registry spec (a helper
    ///   proc, or a class-installer command from another file) or declares
    ///   an [`ArgRole::Body`] argument — a script the member walk does not
    ///   descend into, so any `method` inside it is invisible
    ///   (`foreach m {…} { method $m … }`, `if {…} { method x {} {…} }`).
    ///
    /// Registry data decides both halves: the definer grammar says what a
    /// member word is and which of its arguments declare, and the command
    /// spec says whether a word carries a script. Nothing here names a
    /// command or a keyword.
    ///
    /// A comment line segments to no words at all and is skipped by the
    /// caller, so it never reaches this test.
    fn member_declaration_is_opaque(
        &self,
        grammar: &DefinitionBodyGrammar,
        cmd: &crate::segmenter::SegmentedCommand,
        texts: &[String],
    ) -> bool {
        let Some(keyword) = texts.first() else {
            return false;
        };
        if grammar.member(keyword).is_none() {
            // Not a member word. Unknown to the registry, or script-taking:
            // either way this command can install members out of sight.
            // Roles come from the static table, the per-call resolver *and*
            // the clause grammar's walk (`foreach`'s layout depends on how
            // many var/list pairs it was given, so its `Body` index is only
            // knowable from the words).
            return self.registry.as_ref().is_some_and(|registry| {
                registry.get(keyword).is_none_or(|spec| {
                    let args: Vec<&str> = texts.iter().skip(1).map(String::as_str).collect();
                    let resolved = spec
                        .arg_role_resolver
                        .map_or_default(|resolve| resolve(&args));
                    spec.arg_roles
                        .iter()
                        .chain(resolved.iter())
                        .any(|(_, role)| *role == ArgRole::Body)
                        || spec.clause_plan(&args, None).is_some_and(|plan| {
                            plan.roles.iter().any(|(_, role)| *role == ArgRole::Body)
                        })
                })
            });
        }
        // A `{*}` word the splicer would refuse — anything but a single
        // braced literal, whose element list is the only one knowable
        // without running the program.  Tested per word (not "did any
        // splice happen"), so a command mixing a spliceable and an
        // unspliceable expansion is still opaque.
        if has_unspliceable_expansion(cmd) {
            return true;
        }
        // A computed member **name** — `method $m …`, the installer-loop
        // spelling — declares a member the walk cannot name.  `+ 1` because
        // role indices are relative to the member's arguments while `texts`
        // still carries the keyword at 0.
        //
        // Only the name word is tested.  A parameter list or body word is a
        // *script*, and a script routinely contains `$` and `[` without being
        // dynamic in the sense that matters here (`constructor {x} { set a
        // $x }` is entirely readable); the `{*}` test above is what catches
        // the genuinely reflected signature.
        member_name_is_computed(
            grammar,
            texts,
            self.analysis_context().context().authoring_query(),
        )
    }

    /// Record the per-name members a **literal** loop-installer declares,
    /// even though [`Self::member_declaration_is_opaque`] has already (and
    /// correctly) marked the class's member set incomplete because of it.
    ///
    /// `foreach m {alpha beta gamma} { method $m {args} {…} }` computes
    /// each member's *name* from the loop variable, which is why the
    /// ordinary member walk cannot read it — but the loop's own list is
    /// written right there in the source, so the set of names it will bind
    /// `$m` to really is knowable without running the program. This adds
    /// what can honestly be said on top of the existing abstention; it
    /// never narrows `member_set_incomplete` back to "complete", because
    /// knowing three names is not the same as knowing them all (a sibling
    /// `oo::define` elsewhere, or a second, unreadable installer in the
    /// same body, could still add more).
    ///
    /// Deliberately narrow — every condition below is a bail, not a best
    /// effort, and any miss just leaves the loop as opaque as it already
    /// was:
    ///
    /// * the head word must be a registry-declared "var/list pairs then a
    ///   trailing body" loop shape ([`tcl_registry::Traits::LOOP_LIST_HEADER`]
    ///   plus exactly one [`tcl_registry::repeated::RepeatedArgLayout`]
    ///   covering a var/list pair) — `foreach`/`lmap`, decided from registry
    ///   data, never a keyword;
    /// * exactly one var/list pair (a multi-list `foreach` has no single
    ///   variable a member's name word could unambiguously mean);
    /// * the loop variable is one bare name, not a multi-variable group
    ///   (`foreach {a b} $list …`);
    /// * the list word is a **literal** Tcl list (no `$`/`[`) that parses
    ///   cleanly;
    /// * the body is exactly one member declaration (per `grammar`, unwrapped
    ///   of any `self`/`private`) whose `Name` argument is exactly a
    ///   reference to the loop variable — anything else (a fixed name, a
    ///   name built from more than the bare variable, more than one
    ///   statement) is left unread, exactly as before this ran.
    ///
    /// The recorded member's parameter list is always `params_computed`
    /// (never re-derived from the loop body's own written params, even when
    /// they look literal): a reflective installer's signature can itself be
    /// computed per iteration (`method $m {*}[classDef $m]`), so treating
    /// one binding's `{args}` as representative of every other would be a
    /// fabrication for the general shape this exists to cover.
    fn record_loop_installed_members(
        &self,
        grammar: &DefinitionBodyGrammar,
        cmd: &crate::segmenter::SegmentedCommand,
        class_def: &mut ClassDef,
    ) {
        let Some(keyword) = cmd.texts.first().map(String::as_str) else {
            return;
        };
        let Some(spec) = self.registry.as_deref().and_then(|r| r.get(keyword)) else {
            return;
        };
        // Post-head argument count (`texts` still carries the keyword at 0).
        let post_head = cmd.texts.len().saturating_sub(1);
        let Some((var_idx, list_idx, body_idx)) = loop_installer_pair(spec, post_head) else {
            return;
        };
        let (Some(var_word), Some(list_word), Some(body_word)) = (
            cmd.texts.get(var_idx + 1),
            cmd.texts.get(list_idx + 1),
            cmd.texts.get(body_idx + 1),
        ) else {
            return;
        };
        // The loop variable must be one bare name.
        let Ok(var_names) = self.word_rules().split_list(var_word) else {
            return;
        };
        if var_names.len() != 1 {
            return; // a multi-variable group — no single name a `$var` could mean
        }
        let var_name = &var_names[0];
        if !crate::value_shapes::is_static_var_word(var_name) {
            return;
        }
        let Some(list_tok) = cmd.argv.get(list_idx + 1) else {
            return;
        };
        let list_single = cmd
            .single_token_word
            .get(list_idx + 1)
            .copied()
            .unwrap_or(false);
        let Some(members) = literal_loop_elements(list_word, *list_tok, list_single) else {
            return;
        };
        let Some(body_tok) = cmd.argv.get(body_idx + 1) else {
            return;
        };
        let body_content_start = body_tok.span.start() + u32::from(body_tok.content_offset);
        let Some((kind, body_span)) = loop_installed_member_shape(
            grammar,
            body_word,
            body_content_start,
            self.lexer_config(),
            Some(self.analysis_context().context().authoring_query()),
            var_name,
        ) else {
            return;
        };
        for (name, name_span) in members {
            let md = MethodDef {
                visibility: default_visibility(grammar, &name),
                name,
                params: Vec::new(),
                params_computed: true,
                name_span,
                body_span,
                kind: kind.as_str().to_string(),
                is_self_method: false,
                doc: String::new(),
                forward_target: None,
            };
            // A literal, directly-written declaration elsewhere in the class
            // always outranks a name merely *inferred* from the loop's list —
            // this only ever fills a gap, never overrides real data, however
            // the two are ordered in the source.
            let table = if kind == MethodKind::ClassMethod {
                &mut class_def.class_methods
            } else {
                &mut class_def.methods
            };
            table.entry(md.name.clone()).or_insert(md);
        }
    }

    pub(super) fn record_member_command_references(
        &mut self,
        grammar: &DefinitionBodyGrammar,
        texts: &[String],
        argv: &[Token],
        scope_path: &[usize],
    ) {
        // Unwrap a `self …` (or itcl access-modifier) prefix so a wrapped
        // `self mixin -append …` still contributes its class references.  The
        // returned texts/tokens are the words *after* the effective keyword, so
        // grammar arg-role indices (0-based after the keyword) index them
        // directly.
        let Some((keyword, arg_texts, arg_toks)) = unwrap_wrapper_member(grammar, texts, argv)
        else {
            return;
        };
        let Some(spec) = grammar.member(keyword) else {
            return;
        };
        // `skip_flags` drops `-`-prefixed option words — correct only for the
        // class-list members (`mixin -append …`), where the flags aren't class
        // names.  A `forward` TARGET is a plain command name that may legally
        // begin with `-` (`forward f -foo` delegates to a command named
        // `-foo`), so its `ArgRole::CommandName` recording keeps such words.
        let record = |analyser: &mut Self, name: &str, tok: &Token, skip_flags: bool| {
            if name.is_empty() || crate::naming::is_dynamic_word(name) {
                return;
            }
            if skip_flags && name.starts_with('-') {
                return;
            }
            // `forward go my speak` runs in the namespace of the object, where
            // `my` is a command.
            if grammar.family == tcl_registry::definer::DefinerFamily::TclOo
                && analyser.registry.as_deref().is_some_and(|registry| {
                    registry.resolves_only_in_method_context(name)
                        && !registry.requires_oo_method_frame(name)
                })
            {
                return;
            }
            // A named command reference carries no fixed call arity: a
            // superclass/mixin is not invoked here, and a `forward` target is
            // invoked with a variable number of appended arguments.
            let resolved = analyser.resolve_command_qualified_name(name, scope_path);
            analyser.push_command_reference(name.to_owned(), tok.span, resolved, None);
        };
        if spec.all_args_ref == Some(MemberRefKind::Class) {
            for (name, tok) in arg_texts.iter().zip(arg_toks) {
                record(self, name, tok, true);
            }
        }
        for idx in spec.indices_for_call_in(
            arg_texts,
            Some(self.analysis_context().context().authoring_query()),
            ArgRole::CommandName,
        ) {
            if let (Some(name), Some(tok)) = (arg_texts.get(idx), arg_toks.get(idx)) {
                record(self, name, tok, false);
            }
        }
    }

    pub(super) fn parse_oo_definition_body(
        &mut self,
        body_text: &str,
        body_tok: Token,
        class_def: &mut ClassDef,
        scope_path: &[usize],
        definition: Option<(&'static DefinitionBodyGrammar, TclOoDefinitionSide)>,
        definer_disabled: bool,
    ) {
        if body_tok.kind != TokenType::Str {
            return;
        }
        // Member recognition + argument layout come from the definer's registry
        // grammar; without one (only possible when the analyser has no registry,
        // e.g. a direct unit-test call) there is nothing to walk.
        let Some((grammar, side)) = definition else {
            return;
        };
        let base_offset = body_tok.span.start() + u32::from(body_tok.content_offset);
        let cmds = crate::segmenter::segment_commands_with_offset_and_config(
            self.text_in_region(body_text, body_tok),
            base_offset,
            self.lexer_config(),
        );
        let bodies = self.collect_oo_definition_members(
            (grammar, side),
            &cmds,
            class_def,
            scope_path,
            definer_disabled,
        );
        let completion_owners = self.event_control_body_owners(body_tok);
        self.walk_definition_bodies(
            grammar,
            &cmds,
            bodies,
            completion_owners.as_ref(),
            class_def,
            scope_path,
        );
    }

    /// Walk the bodies that the members `cmds` of a definition of `class_def`
    /// declare.
    fn walk_definition_bodies(
        &mut self,
        grammar: &DefinitionBodyGrammar,
        cmds: &[crate::segmenter::SegmentedCommand],
        CollectedDefinitionBodies {
            methods: method_bodies,
            accessors: accessor_bodies,
            initialisers: init_bodies,
        }: CollectedDefinitionBodies,
        completion_owners: Option<&std::sync::Arc<[Span]>>,
        class_def: &mut ClassDef,
        scope_path: &[usize],
    ) {
        // The methods walked below home under the class's qualified name.
        let class_qualified = class_def.qualified_name.clone();
        // A bareword-callable-from-this-class fact, gathered before the
        // per-method body walk below starts (so it's already populated by the
        // time member-lookup
        // consumers — go-to-definition / hover — read `class_def`, and
        // regardless of *which* method body called `link`).
        self.collect_oo_links(&method_bodies, class_def);

        // Walk each method / accessor / class-init body in its own
        // `Method` scope with the formal parameters and the class's instance
        // variables pre-bound.
        let class_variables = class_def.variables.clone();
        // Map each declared instance-variable name to its `variable v`
        // declaration name-token span, so the per-method seeding below anchors
        // the object variable's definition at the declaration rather than the
        // whole method body.
        let var_decl_spans = collect_var_decl_spans(
            (&self.source, self.lexer_config()),
            grammar,
            cmds,
            &class_variables,
        );
        // `TclOO` method bodies resolve bare commands globally (object-ns
        // semantics — see `Scope::oo_global_resolution`); snit / itcl
        // members resolve in the type / class namespace.
        let oo_global = matches!(grammar.family, tcl_registry::definer::DefinerFamily::TclOo);
        // The class-level `initialise` body runs first and in a scope of its
        // own, so the class-scoped variables it declares are visible to this
        // class's own method / accessor bodies below — and to no other
        // class's.
        let mut class_variables = class_variables;
        let mut var_decl_spans = var_decl_spans;
        for mb in &init_bodies {
            for (name, span) in
                self.walk_class_init_body(&class_variables, &class_qualified, scope_path, mb)
            {
                if !class_variables.contains(&name) {
                    class_variables.push(name.clone());
                }
                var_decl_spans.entry(name).or_insert(span);
            }
        }
        let methods = method_bodies.iter().map(|mb| (mb, completion_owners));
        let accessors = accessor_bodies.iter().map(|mb| (mb, None));
        for (mb, owners) in methods.chain(accessors) {
            let owners = owners.filter(|_| {
                self.is_written_braced_body(mb.body_tok)
                    && super::scope::inner_of(&self.source, mb.body_tok)
                        .is_some_and(|(inner, _)| inner == mb.body_text)
            });
            let enclosing = self.replace_event_control_body(mb.body_tok, owners.cloned());
            self.walk_method_body(
                &class_variables,
                &var_decl_spans,
                &class_qualified,
                scope_path,
                mb,
                oo_global,
            );
            self.event_control_body = enclosing;
        }
    }

    /// Collect an OO definition body's members: update the class facts and
    /// retain body-bearing members for the later scope walk.
    fn collect_oo_definition_members(
        &mut self,
        definition: (&DefinitionBodyGrammar, TclOoDefinitionSide),
        cmds: &[crate::segmenter::SegmentedCommand],
        class_def: &mut ClassDef,
        scope_path: &[usize],
        definer_disabled: bool,
    ) -> CollectedDefinitionBodies {
        let mut bodies = CollectedDefinitionBodies::default();
        for cmd in cmds {
            if !cmd.is_partial && !cmd.argv.is_empty() {
                self.collect_oo_definition_member(
                    definition,
                    cmd,
                    class_def,
                    scope_path,
                    definer_disabled,
                    &mut bodies,
                );
            }
        }
        document_members(class_def, cmds);
        bodies
    }

    /// E002 / E003 / E005 for the word count of one definition member call
    /// (`texts[0]` the keyword), when the registry pins one (#2606,
    /// [`MemberSpec::word_count`]). A wrapper's prefix form (`self method m
    /// {}`) counts its inner member; a member the dialect lacks abstains (its
    /// W002 covers it), as does a caller that saw a `{*}` word.
    fn check_definition_member_word_count(
        &mut self,
        (grammar, mut side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        texts: &[String],
        argv: &[Token],
    ) {
        let context = self.analysis_context();
        let dialect = context.context().authoring_query();
        for (i, (keyword, &token)) in texts.iter().zip(argv).enumerate() {
            let Some(member) = grammar.tcloo_definition_member(keyword, side, Some(dialect)) else {
                return;
            };
            if member
                .surface
                .is_some_and(|surface| !surface_admits(surface, Some(&dialect)))
            {
                return;
            }
            if member.kind == MemberKind::Wrapper {
                side = side.wrapped_by(member);
                continue;
            }
            if let Some(counted) = member.counted_words_in(&texts[i + 1..], Some(dialect)) {
                drop(context);
                super::diagnostics::emit_definition_member_word_count(
                    self,
                    (keyword, token),
                    argv.get(i + 1..).unwrap_or(&[]),
                    &counted,
                );
            }
            return;
        }
    }

    /// Check the inline form at either dispatch site. A single script
    /// argument is counted by the definition-body walker.
    pub(super) fn check_inline_definition_word_count(
        &mut self,
        cmd_name: &str,
        at: u32,
        (args, arg_tokens): (&[String], &[Token]),
        expanded: &[bool],
    ) {
        let definer = self.definer_identity(cmd_name, at);
        let Some(grammar) = self.definition_grammar(&definer) else {
            return;
        };
        let Some(side) = self
            .resolve_analyser_hook(cmd_name, args)
            .and_then(TclOoDefinitionSide::for_hook)
            .or_else(|| {
                self.defines_positional_tcloo_class(cmd_name, at)
                    .then_some(TclOoDefinitionSide::Class)
            })
        else {
            return;
        };
        if args.len() < 2 || expanded.iter().any(|&e| e) || self.command_dialect_disabled(cmd_name)
        {
            return;
        }
        // The body walker handles a braced script. A bare script consisting
        // of one member name can be counted at this dispatch site.
        if args.len() == 2
            && arg_tokens
                .get(1)
                .is_none_or(|token| token.kind == TokenType::Str)
        {
            return;
        }
        let (texts, tokens) = (&args[1..], arg_tokens.get(1..).unwrap_or(&[]));
        let member_words = self.canonical_definition_words((grammar, side), texts);
        if self
            .definition_prefix_command(
                (grammar, side),
                (texts, &member_words),
                (args.len() == 2).then_some(0),
            )
            .is_some()
        {
            return;
        }
        if let Some(inner) = expand_wrapper_block_members(
            &self.source,
            grammar,
            &member_words,
            tokens,
            self.lexer_config(),
        ) {
            for member in inner.iter().filter(|m| m.words_known) {
                let canonical = self.canonical_definition_words((grammar, side), &member.texts);
                if self
                    .definition_prefix_command(
                        (grammar, side),
                        (&member.texts, &canonical),
                        Some(1),
                    )
                    .is_some()
                {
                    continue;
                }
                self.check_definition_member_word_count(
                    (grammar, side),
                    &member.texts,
                    &member.argv,
                );
            }
        } else {
            self.check_definition_member_word_count((grammar, side), texts, tokens);
        }
    }

    /// Canonicalise member heads for consumers of the exact grammar. Leave
    /// every data word and source token as written.
    pub(super) fn canonical_definition_words<'a>(
        &self,
        (grammar, side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        texts: &'a [String],
    ) -> std::borrow::Cow<'a, [String]> {
        let context = self.analysis_context();
        let dialect = context.context().authoring_query();
        let mut words = std::borrow::Cow::Borrowed(texts);
        for (index, keyword) in grammar.respelled_members(texts, side, Some(dialect)) {
            keyword.clone_into(&mut words.to_mut()[index]);
        }
        words
    }

    /// Exact local commands precede abbreviations. A script head also looks
    /// up an exact global command before the namespace's unknown handler.
    pub(super) fn definition_prefix_command(
        &self,
        (grammar, mut side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        (written, canonical): (&[String], &[String]),
        script_head: Option<usize>,
    ) -> Option<(usize, String)> {
        if grammar.family != tcl_registry::definer::DefinerFamily::TclOo {
            return None;
        }
        for (index, (name, resolved)) in written.iter().zip(canonical).enumerate() {
            let member = grammar.member(resolved)?;
            if name != resolved {
                let local = crate::naming::qualify(side.namespace(), name);
                if self.result.all_procs.contains_key(&local) {
                    return Some((index, local));
                }
                if script_head == Some(index) {
                    let global = crate::naming::qualify("::", name);
                    if self.result.all_procs.contains_key(&global)
                        || self
                            .registry
                            .as_deref()
                            .is_some_and(|r| r.declares_command_at(name))
                    {
                        return Some((index, global));
                    }
                }
            }
            if member.kind != MemberKind::Wrapper {
                break;
            }
            side = side.wrapped_by(member);
        }
        None
    }

    pub(super) fn record_definition_prefix_command(
        &mut self,
        name: &str,
        token: Token,
        resolved: String,
    ) {
        let (namespace, _) = crate::naming::key_holder_and_tail(&resolved);
        self.result
            .namespace_overrides
            .push((token.span, namespace.to_owned()));
        self.push_command_reference(name.to_owned(), token.span, resolved, None);
    }

    /// Record the first word of a `TclOO` definition-script command that is
    /// no member of the grammar as an ordinary command call, so W123 reports
    /// a misspelt keyword (#2606).
    ///
    /// A definition script is a Tcl script: tclsh 8.6.18, 9.0.4 and 9.1 run
    /// it in the definer's own namespace and then fall back to global, so
    /// `puts hi` or `set x 1` in a class body work and `methodd foo {} {}`
    /// fails with `invalid command name "methodd"`. The word is resolved
    /// globally; a document command with the same tail in another namespace
    /// abstains, because `proc ::oo::define::kw` is the documented way to add
    /// a definition keyword. Abstains for a non-`TclOO` grammar, a class
    /// made by a user metaclass (its constructor may not run `oo::define`),
    /// a disabled definer (its W002 covers the construct), and a relative
    /// qualified or substituted word.
    pub(super) fn record_definition_script_command(
        &mut self,
        (grammar, side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        (name, tok): (&str, Token),
        metaclass: &str,
        definer_disabled: bool,
    ) {
        if grammar.family != tcl_registry::definer::DefinerFamily::TclOo
            || definer_disabled
            || grammar
                .tcloo_definition_member(
                    name,
                    side,
                    Some(self.analysis_context().context().authoring_query()),
                )
                .is_some()
            || name.is_empty()
            || crate::naming::is_dynamic_word(name)
            || (name.contains("::") && !name.starts_with("::"))
            || grammar.is_tcloo_qualified_member(name)
            || self
                .registry
                .as_deref()
                .is_none_or(|registry| registry.get(metaclass).is_none())
        {
            return;
        }
        let local = crate::naming::qualify(side.namespace(), name);
        if self.result.all_procs.contains_key(&local) {
            self.record_definition_prefix_command(name, tok, local);
            return;
        }
        let tail = format!("::{}", name.trim_start_matches("::"));
        if !name.starts_with("::")
            && self
                .result
                .all_procs
                .keys()
                .any(|qn| qn.ends_with(&tail) && *qn != tail)
        {
            return;
        }
        self.push_command_reference(name.to_owned(), tok.span, tail, None);
    }

    /// Process one segmented OO definition member using only its registered
    /// grammar, including wrapper expansion and profile-aware argument roles.
    fn collect_oo_definition_member(
        &mut self,
        (grammar, side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        cmd: &crate::segmenter::SegmentedCommand,
        class_def: &mut ClassDef,
        scope_path: &[usize],
        definer_disabled: bool,
        bodies: &mut CollectedDefinitionBodies,
    ) {
        let spliced = splice_static_member_expansions(&self.source, cmd, self.lexer_config());
        let (texts, argv) = spliced.as_ref().map_or(
            (cmd.texts.as_slice(), cmd.argv.as_slice()),
            |(texts, argv)| (texts.as_slice(), argv.as_slice()),
        );
        let written = texts;
        let canonical = self.canonical_definition_words((grammar, side), written);
        let texts = canonical.as_ref();
        if let Some((index, resolved)) =
            self.definition_prefix_command((grammar, side), (written, texts), Some(0))
        {
            if let Some(token) = argv.get(index) {
                self.record_definition_prefix_command(&written[index], *token, resolved);
            }
            return;
        }
        if let (Some(subcmd), Some(token)) = (texts.first(), argv.first()) {
            self.emit_w002_oo_member_disabled(grammar, subcmd, *token, definer_disabled);
            let metaclass = class_def.metaclass.clone();
            self.record_definition_script_command(
                (grammar, side),
                (subcmd, *token),
                &metaclass,
                definer_disabled,
            );
        }
        if let Some(member) = texts.first().and_then(|subcmd| grammar.member(subcmd))
            && self.emit_w002_oo_member_option_disabled(
                member,
                &texts[1..],
                &argv[1..],
                definer_disabled,
            )
        {
            return;
        }
        class_def.member_set_incomplete |= texts
            .first()
            .and_then(|word| grammar.member(word))
            .is_some_and(|member| changes_object_class(member, side));
        if self.member_declaration_is_opaque(grammar, cmd, texts) {
            class_def.member_set_incomplete = true;
            self.record_loop_installed_members(grammar, cmd, class_def);
        }
        let expanded =
            expand_wrapper_block_members(&self.source, grammar, texts, argv, self.lexer_config());
        let words_known = !has_unspliceable_expansion(cmd);
        let member_calls: Vec<MemberCall<'_>> = expanded.as_ref().map_or_else(
            || vec![(written, argv, words_known)],
            |inner| {
                inner
                    .iter()
                    .map(|m| (m.texts.as_slice(), m.argv.as_slice(), m.words_known))
                    .collect()
            },
        );
        self.collect_definition_member_calls(
            (grammar, side),
            (&member_calls, expanded.is_some()),
            class_def,
            scope_path,
            definer_disabled,
            bodies,
        );
        collect_class_level_bodies(
            grammar,
            texts,
            argv,
            Some(self.analysis_context().context().authoring_query()),
            &mut bodies.accessors,
            &mut bodies.initialisers,
        );
    }

    /// The members one definition command declares: itself, or, `from_block`,
    /// the commands of its wrapper's block.
    fn collect_definition_member_calls(
        &mut self,
        (grammar, side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        (calls, from_block): (&[MemberCall<'_>], bool),
        class_def: &mut ClassDef,
        scope_path: &[usize],
        definer_disabled: bool,
        bodies: &mut CollectedDefinitionBodies,
    ) {
        for (texts, argv, words_known) in calls.iter().copied() {
            let canonical = self.canonical_definition_words((grammar, side), texts);
            if from_block
                && let Some((index, resolved)) =
                    self.definition_prefix_command((grammar, side), (texts, &canonical), Some(1))
            {
                if let Some(token) = argv.get(index) {
                    self.record_definition_prefix_command(&texts[index], *token, resolved);
                }
                continue;
            }
            if words_known && !definer_disabled {
                self.check_definition_member_word_count((grammar, side), texts, argv);
            }
            let texts = canonical.as_ref();
            if !self.is_definition_member((grammar, side), texts) {
                class_def.member_set_incomplete |= texts
                    .first()
                    .is_some_and(|word| grammar.is_tcloo_qualified_member(word));
                continue;
            }
            self.collect_resolved_definition_member(
                grammar,
                (texts, argv),
                class_def,
                scope_path,
                bodies,
            );
        }
    }

    fn is_definition_member(
        &self,
        (grammar, side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        statement: &[String],
    ) -> bool {
        let context = self.analysis_context();
        let query = Some(context.context().authoring_query());
        statement
            .first()
            .and_then(|word| grammar.tcloo_definition_member(word, side, query))
            .is_some()
    }

    fn collect_resolved_definition_member(
        &mut self,
        grammar: &DefinitionBodyGrammar,
        (texts, argv): (&[String], &[Token]),
        class_def: &mut ClassDef,
        scope_path: &[usize],
        bodies: &mut CollectedDefinitionBodies,
    ) {
        if let Some((keyword, args)) = texts.split_first()
            && let Some(member) = grammar.member(keyword)
        {
            let tokens = argv.get(1..).unwrap_or(&[]);
            let parameter_indices: Vec<usize> = member
                .indices_for_call_in(
                    args,
                    Some(self.analysis_context().context().authoring_query()),
                    ArgRole::ParamList,
                )
                .collect();
            super::diagnostics::emit_invalid_formal_parameter_list_diagnostics(
                self,
                args,
                tokens,
                &parameter_indices,
            );
        }
        apply_oo_subcommand_in(
            grammar,
            texts,
            argv,
            class_def,
            MemberDialect {
                surface: Some(self.analysis_context().context().authoring_query()),
                rules: self.word_rules(),
            },
        );
        self.record_member_command_references(grammar, texts, argv, scope_path);
        if let Some(method) = collect_method_body(
            grammar,
            texts,
            argv,
            Some(self.analysis_context().context().authoring_query()),
            self.word_rules(),
        ) {
            bodies.methods.push(method);
        }
    }

    /// Walk one class-level `initialise` / `initialize` body in a scope
    /// **keyed on the class**, and report the variables it declared there.
    ///
    /// The body is not a method — calling `self` / `classvariable` / `link`
    /// inside it is a runtime error ("`self` may only be called from inside
    /// a method", tclsh 9.0.4) — but it does run in a *per-class* frame:
    /// `namespace current` there is that class object's own namespace
    /// (`::oo::Obj20` for one class, `::oo::Obj22` for the next), with
    /// `namespace path` = `::oo::Helpers ::oo`. Walking every sibling
    /// class's init body in the one shared enclosing scope collided their
    /// declarations: a `classvariable NAME` read in *any* class's property
    /// setter then resolved to whichever class came first in the file, and
    /// find-references merged both classes' declarations into a single
    /// symbol — a definitive wrong answer on a statically decidable case,
    /// and one a rename would act on. tclsh 9.0.4 keeps
    /// the two independent: two `oo::configurable` classes whose setters
    /// each check their own `initialize`-declared list correctly reject the
    /// other's values.
    ///
    /// Returned names are seeded into this class's method bodies by the
    /// caller, which is what makes a setter's `classvariable NAME` read
    /// reach its own class's declaration. Deliberately unconditional, the
    /// same approximation the instance-`variable` seeding beside it already
    /// makes: the analyser does not track which methods actually issued the
    /// `classvariable` link, so a name declared in the init body is treated
    /// as visible (defined, never unused-warned) throughout the class.
    ///
    /// Walked inline rather than through `deferred_bodies` — a class-level
    /// init script is not one of the per-item-rebuildable method bodies,
    /// and this is the same inline walk it always had.
    fn walk_class_init_body(
        &mut self,
        class_variables: &[String],
        class_qualified: &str,
        scope_path: &[usize],
        mb: &CollectedMethodBody,
    ) -> Vec<(String, Span)> {
        if mb.body_tok.kind != TokenType::Str {
            return Vec::new();
        }
        let init_qn = if class_qualified.is_empty() {
            mb.name.clone()
        } else {
            format!("{class_qualified}::{}", mb.name)
        };
        let Some(init_idx) =
            scope_at_mut(&mut self.result.global_scope, scope_path).map(|parent| {
                let mut child = Scope::new(ScopeKind::Method, init_qn);
                child.body_span = Some(mb.body_tok.span);
                // The object frame resolves bare commands globally, exactly as a
                // method body's does — `namespace path` is `::oo::Helpers ::oo`
                // and the class's *defining* namespace is not searched.
                child.oo_global_resolution = true;
                // ...but it is NOT a method invocation, so `oo_method_frame`
                // stays false. The two facts
                // diverge here and nowhere else: the family *resolves*
                // (`namespace which -command link` → `::oo::Helpers::link`,
                // so W123 must stay silent) yet all but `my` raise `… may
                // only be called from inside a method` when called, so
                // completion and hover must not offer them. `my` is the
                // exception because it is `::oo::ObjN::my` rather than an
                // `::oo::Helpers` member and a class is an object — `my new`
                // in an `initialize` body really does make an instance.
                child.oo_method_frame = false;
                parent.children.push(child);
                parent.children.len() - 1
            })
        else {
            return Vec::new();
        };
        let mut init_path = scope_path.to_vec();
        init_path.push(init_idx);
        let body_start = mb.body_tok.span.start();
        for var in class_variables {
            let base = crate::naming::normalise_var_name(var);
            if base.is_empty() {
                continue;
            }
            self.define_var(
                base,
                mb.body_tok,
                &init_path,
                false,
                Some(Span::new(body_start, body_start)),
            );
        }
        let seeded: std::collections::HashSet<String> = class_variables
            .iter()
            .map(|v| crate::naming::normalise_var_name(v).to_string())
            .collect();
        self.analyse_body(&mb.body_text, mb.body_tok, &init_path);
        // Whatever the walk itself recorded in this scope — no second,
        // name-matching parser here; the registry-driven walk already knows
        // which words a `variable` / `const` statement declares.
        super::scope::scope_at(&self.result.global_scope, &init_path).map_or_else(
            Vec::new,
            |scope| {
                scope
                    .variables
                    .iter()
                    .filter(|(name, _)| !seeded.contains(name.as_str()))
                    .map(|(name, def)| (name.clone(), def.definition_span))
                    .collect()
            },
        )
    }

    /// Scan every collected method/constructor/destructor body's own
    /// top-level statements for a `link`-headed call (`oo::Helpers::link`,
    /// a genuine core `TclOO` builtin since 8.6 — `TclOOLinkObjCmd`, on
    /// every method body's namespace path via `::oo::Helpers`), recording each
    /// alias into [`ClassDef::linked_members`].
    ///
    /// `link NAME` installs a per-object-namespace command `NAME` that
    /// dispatches to `my NAME`; `link {NAME TARGET}` dispatches to `my
    /// TARGET` instead. Each argument word of one `link` call is an
    /// independent alias (`link foo bar` installs both `foo` and `bar`),
    /// and a name/target built from a variable or command substitution is
    /// skipped (mirrors [`crate::alias::detect_interp_alias`]'s
    /// literal-only requirement — no lattice lookup here, this runs
    /// before the per-method scope walk even exists).
    ///
    /// Deliberately shallow: only a `link` call written directly at a
    /// body's own top level is recognised, not one nested inside an
    /// `if`/`catch`/… body argument — the same scope boundary
    /// `scan_my_method_region`/`scan_obj_method_region` (`references.rs`)
    /// already accept for this class of "scan a method body for one
    /// specific call shape" problem.
    fn collect_oo_links(&self, method_bodies: &[CollectedMethodBody], class_def: &mut ClassDef) {
        for mb in method_bodies {
            if mb.body_tok.kind != TokenType::Str {
                continue;
            }
            let base = mb.body_tok.span.start() + u32::from(mb.body_tok.content_offset);
            let cmds = crate::segmenter::segment_commands_with_offset_and_config(
                &mb.body_text,
                base,
                self.lexer_config(),
            );
            for cmd in &cmds {
                // `link` is deliberately *not* a method-dispatch keyword:
                // it *creates* per-object bareword commands
                // rather than dispatching one, so the barewords it installs
                // are per-class data, not language keywords. That creation
                // is itself a declared behavioural fact —
                // `Traits::TCLOO_BINDS_METHOD_ALIAS` — so the head is
                // recognised through the registry rather than by its
                // spelling; a dialect without `link` (8.5, or
                // 8.6 with no `ooutil`) therefore records no aliases here.
                if cmd.is_partial
                    || !cmd.texts.first().is_some_and(|head| {
                        self.registry
                            .as_deref()
                            .is_some_and(|r| r.binds_method_alias(head))
                    })
                {
                    continue;
                }
                for word in cmd.texts.iter().skip(1) {
                    if crate::naming::is_dynamic_word(word) {
                        continue;
                    }
                    match crate::tcl_expr_eval::split_tcl_list(word, self.word_rules()).as_slice() {
                        [name] if !name.is_empty() => {
                            let key = name.trim_start_matches("::").to_string();
                            class_def.linked_members.entry(key.clone()).or_insert(key);
                        }
                        [name, target] if !name.is_empty() => {
                            class_def
                                .linked_members
                                .entry(name.trim_start_matches("::").to_string())
                                .or_insert_with(|| target.clone());
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Walk a single `TclOO` method body in a fresh [`ScopeKind::Method`] scope.
    ///
    /// Pre-binds the method's formal parameters and the class's instance
    /// `variable`s as defined-but-not-warned locals (so reads of them do not
    /// false-fire W210 read-before-set / W214 unused), then re-walks the body
    /// through [`Self::analyse_body`] so its `$obj method` / `[cmd] method`
    /// dispatch sites are recorded (with `in_method = true`) for the W307 /
    /// W308 post-pass.
    fn walk_method_body(
        &mut self,
        class_variables: &[String],
        var_decl_spans: &std::collections::HashMap<String, Span>,
        class_qualified: &str,
        scope_path: &[usize],
        mb: &CollectedMethodBody,
        oo_global_resolution: bool,
    ) {
        if mb.body_tok.kind != TokenType::Str {
            return;
        }
        let method_qn = if class_qualified.is_empty() {
            mb.name.clone()
        } else {
            format!("{class_qualified}::{}", mb.name)
        };
        // Instance-side `TclOO` method of a statically-named class:
        // `[self class]` answers the defining class in this frame, so
        // record the fact for the constant command-substitution fold.
        // `oo_global_resolution` is exactly the
        // `TclOO`-family gate (snit / itcl walkers pass `false`);
        // class-side members abstain (`self class` never answers the
        // written class there); a synthetic key (`::@objdefine@…`) is
        // not a class name.
        let oo_defining_class = (oo_global_resolution
            && !mb.class_side
            && !class_qualified.is_empty()
            && !class_qualified.contains('@'))
        .then(|| class_qualified.to_owned());
        let Some(method_idx) = ({
            scope_at_mut(&mut self.result.global_scope, scope_path).map(|parent| {
                let mut child = Scope::new(ScopeKind::Method, method_qn.clone());
                child.body_span = Some(mb.body_tok.span);
                child.oo_global_resolution = oo_global_resolution;
                // A real method invocation, unlike the class-level
                // `initialise` frame `walk_class_init_body` opens: the whole
                // `oo::Helpers` family is callable here, not merely
                // resolvable (tclsh 9.0.4 inside a constructor: `link zzz`
                // returns `::oo::ObjN::zzz`).
                child.oo_method_frame = oo_global_resolution;
                child.oo_defining_class.clone_from(&oo_defining_class);
                parent.children.push(child);
                parent.children.len() - 1
            })
        }) else {
            return;
        };
        let mut method_path = scope_path.to_vec();
        method_path.push(method_idx);
        // Formal parameters — defined, never unused-warned.  Anchor each
        // param's definition span at its name in the param-list literal so
        // go-to-definition / references / rename resolve to the
        // parameter, not the whole method body.  Falls back to the body token
        // when the param-list word or a name can't be located.
        let param_spans = mb
            .params_tok
            .map(|pt| param_name_spans_for_token(&self.source, pt));
        for (i, p) in mb.params.iter().enumerate() {
            let def_span = param_spans.as_ref().and_then(|s| s.get(i).copied());
            self.define_var(&p.name, mb.body_tok, &method_path, false, def_span);
        }
        if let Some(pt) = mb.params_tok {
            self.emit_w218_args_not_final(&mb.params, param_spans.as_deref().unwrap_or(&[]), pt);
        }
        // Class instance variables — visible in every method body.  Anchor
        // each one's definition span at its `variable v` declaration token
        // A seeded var must NEVER take the whole method-body span as its
        // `definition_span`, or a rename would rewrite the entire body.  When
        // the declaration span is unknown (e.g. a snit implicit var) fall back
        // to a zero-width span at the body start — harmless, never destructive.
        let body_start = mb.body_tok.span.start();
        for var in class_variables {
            let base = crate::naming::normalise_var_name(var);
            if base.is_empty() || mb.params.iter().any(|p| p.name == base) {
                continue;
            }
            let def_span = var_decl_spans
                .get(base)
                .copied()
                .unwrap_or_else(|| Span::new(body_start, body_start));
            self.define_var(base, mb.body_tok, &method_path, false, Some(def_span));
        }
        // Per-item shell pass: defer the method body for an isolated pass like
        // `handle_proc_command`.  Carry the method's qualified name as
        // `scope_name` (so the duplicate detector keys each method distinctly),
        // the class's *defining* namespace (so command/var resolution in the
        // isolated `Method` scope matches the whole-file walk), the formal
        // params, and the class instance variables (pre-bound in every method).
        if self.defer_proc_bodies {
            // Same rule `handle_proc_command` records for a deferred proc body:
            // the command-resolution namespace, so the isolated per-item rebuild
            // and the whole-file walk agree even when the class definer ran
            // inside a qualified-name proc.
            let namespace = self.command_resolution_namespace(scope_path);
            let safe_interp_ctx = self.safe_interp_ctx_snapshot();
            self.deferred_bodies.push(super::per_item::DeferredBody {
                body_text: std::sync::Arc::from(mb.body_text.as_str()),
                body_tok: mb.body_tok,
                scope_path: method_path,
                is_method: true,
                oo_global_resolution,
                namespace,
                scope_name: method_qn,
                params: mb.params.clone(),
                completion_owner: self.event_control_body_owners(mb.body_tok),
                // The shell walk above already seeded these with their real
                // declaration spans; the graft keeps the shell's span, so
                // the deferred body pass only needs the names.
                seeded_variables: class_variables.to_vec(),
                // Attached later by `fill_deferred_bodies` for bodies with a
                // fold candidate.
                command_trust: None,
                ensemble_targets: Vec::new(),
                prefixless_ensembles: Vec::new(),
                identities: None,
                oo_defining_class,
                safe_interp_ctx,
            });
        } else {
            self.analyse_body(&mb.body_text, mb.body_tok, &method_path);
        }
    }

    /// Handle a snit (tcllib) type/widget definition —
    /// ``snit::type``/``snit::widget``/``snit::widgetadaptor Name { body }``
    /// (and their `::`-qualified forms).  Snit reinterprets its body as a
    /// class description, exactly like an `oo::class` body, so we model it as
    /// a real [`ClassDef`] with method scopes — object dispatch inside method
    /// bodies (`$self foo`, `$component bar`) is then recognised as in-method
    /// dispatch (no false W307) and snit's implicit instance variables don't
    /// surface as read-before-set / unused.
    pub(super) fn handle_snit_type_command(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) -> bool {
        // Which commands are snit definers, their member sub-keywords + argument
        // layout, and the variables snit injects into member bodies are all
        // registry data (a `Snit`-family definition-body grammar) — not a
        // hardcoded name / member / implicit-var list.  A new snit-like definer
        // is picked up automatically once its spec carries the grammar.  The
        // grammar is `&'static`, so it outlives the immutable registry borrow
        // released here before the `&mut self` work below.
        let imported = self.imported_registry_command(cmd_name, scope_path);
        let cmd_name = imported.as_deref().unwrap_or(cmd_name);
        let Some(grammar) = self
            .definition_grammar(cmd_name)
            .filter(|g| g.family == tcl_registry::definer::DefinerFamily::Snit)
        else {
            return false;
        };
        if args.len() < 2 || arg_tokens.len() < 2 {
            return false;
        }
        let raw_name = &args[0];
        let body = &args[1];
        // A relative type name homes to the namespace current at the call —
        // the command-resolution namespace, so a `snit::type` created inside
        // `proc ::ns::p {}` becomes `::ns::T`.
        let ns_prefix = self.command_resolution_namespace(scope_path);
        // Constructed key in, construction-inverse tail out: a colon
        // trim or `rsplit("::")` would collapse a lone-colon name.
        let qualified = super::handlers::qualify(&ns_prefix, raw_name);
        let simple = crate::naming::key_tail(&qualified).to_string();
        let name_span = arg_tokens[0].span;
        // **W314** — the class name has no absolute written form.
        self.emit_w314_no_absolute_name(raw_name, name_span);
        let body_tok = arg_tokens[1];
        let doc = std::mem::take(&mut self.last_comment);
        let mut class = ClassDef {
            name: simple.clone(),
            qualified_name: qualified.clone(),
            name_span,
            body_span: body_tok.span,
            metaclass: cmd_name.to_string(),
            metaclass_provenance: super::types::MetaclassProvenance::Observed,
            doc,
            ..Default::default()
        };
        if !body.is_empty() {
            let definer = SnitDefiner { grammar };
            self.parse_snit_definition_body(
                body, body_tok, &mut class, &qualified, scope_path, &definer,
            );
        }
        // For `my`-dispatch resolution — see
        // `class_body_spans`'s doc.
        self.result
            .class_body_spans
            .push((qualified.clone(), class.body_span));
        self.result.all_classes.insert(qualified, class.clone());
        let path = scope_path.to_vec();
        if let Some(scope) = scope_at_mut(&mut self.result.global_scope, &path) {
            scope.classes.insert(simple, class);
        }
        true
    }

    /// Parse a snit type/widget body into methods + variable declarations, in
    /// two passes (so a method can reference any instance/type variable
    /// regardless of declaration order).
    fn parse_snit_definition_body(
        &mut self,
        body: &str,
        body_tok: Token,
        class_def: &mut ClassDef,
        class_qualified: &str,
        scope_path: &[usize],
        definer: &SnitDefiner,
    ) {
        if body_tok.kind != TokenType::Str {
            return;
        }
        let grammar = definer.grammar;
        let base_offset = body_tok.span.start() + u32::from(body_tok.content_offset);
        let cmds = crate::segmenter::segment_commands_with_offset_and_config(
            self.text_in_region(body, body_tok),
            base_offset,
            self.lexer_config(),
        );

        // The variables snit injects into every member body come from the
        // definer's registry grammar (`implicit_vars`); the widget grammar's
        // list already includes the widget-only `win` / `hull` pair.
        let implicit_vars = grammar.implicit_vars;
        let mut instance_vars: Vec<String> =
            implicit_vars.iter().map(|s| (*s).to_string()).collect();
        let mut type_vars: Vec<String> = SNIT_TYPE_IMPLICIT
            .iter()
            .map(|s| (*s).to_string())
            .collect();

        // First pass: collect declared instance / type variable + component
        // names.  Which members declare state, and whose, is each statement's
        // row (`StateDeclaration`'s scope: per-type state is the type
        // variables', per-instance the instance variables'); which argument
        // holds the name is the member's registry layout.
        let context = self.analysis_context();
        let dialect = Some(context.context().authoring_query());
        for cmd in &cmds {
            if cmd.is_partial {
                continue;
            }
            let Some(statement) = MemberStatement::read(grammar, &cmd.texts, &cmd.argv, dialect)
            else {
                continue;
            };
            let MemberLanding::State(scope) = statement.landing() else {
                continue;
            };
            let args = statement.args();
            let Some(name) = statement
                .member
                .indices_for_call_in(args, dialect, ArgRole::VarWrite)
                .next()
                .and_then(|i| args.get(i))
            else {
                continue;
            };
            match scope {
                StateScope::PerType => type_vars.push(name.clone()),
                StateScope::PerInstance => instance_vars.push(name.clone()),
                // An option is configured through the instance, not read as
                // a variable of its own.
                StateScope::Option => {}
            }
        }

        // Record the *explicit* instance + type variables on the class —
        // method-scope seeding and the W307 dispatch-source suppression both
        // read `ClassDef::variables`.  The base grammar's implicit scalars
        // (`self`/`selfns`/`type`/`options` — `SNIT_GRAMMAR.implicit_vars`,
        // shared by every snit definer) and the type-implicit `type` are
        // filtered; a widget's injected `win`/`hull` (the extra names its
        // own grammar adds on top of the base set) are kept — they are real
        // per-instance variables worth surfacing on the class record.
        let base_implicits = tcl_registry::definer::SNIT_GRAMMAR.implicit_vars;
        class_def.variables = instance_vars
            .iter()
            .filter(|v| !base_implicits.contains(&v.as_str()))
            .chain(
                type_vars
                    .iter()
                    .filter(|v| !SNIT_TYPE_IMPLICIT.contains(&v.as_str())),
            )
            .cloned()
            .collect();

        // Second pass: analyse method-bearing declarations in method scopes.
        for cmd in &cmds {
            if cmd.is_partial || cmd.texts.is_empty() {
                continue;
            }
            let mut ctx = ClassBodyCtx {
                grammar,
                class_def,
                class_qualified,
                scope_path,
            };
            self.dispatch_snit_member(cmd, &mut ctx, &instance_vars, &type_vars);
        }
        document_members(class_def, &cmds);
    }

    /// Dispatch one snit body statement by its row: a callable or a
    /// definition-time script to the method extractor, a namespace procedure
    /// to the ordinary proc handler.  Split out of
    /// [`Self::parse_snit_definition_body`] so the two-pass walk stays small.
    ///
    /// Recognition, argument layout (which words are the name / parameter list
    /// / value var / body) and what the statement declares all come from its
    /// registry row ([`member_landing`], the routing the `TclOO` fold shares):
    /// a type-object row's body sees the type variables and lands among the
    /// class methods, an instance row's sees the instance variables.  Only the
    /// synthetic name of the nameless forms is decided here.
    fn dispatch_snit_member(
        &mut self,
        cmd: &crate::segmenter::SegmentedCommand,
        ctx: &mut ClassBodyCtx<'_>,
        instance_vars: &[String],
        type_vars: &[String],
    ) {
        let context = self.analysis_context();
        let dialect = Some(context.context().authoring_query());
        let (sub_args, sub_tokens) = (&cmd.texts[1..], cmd.argv.get(1..).unwrap_or(&[]));
        if let Some(member) = ctx.grammar.member(&cmd.texts[0]) {
            let parameter_indices: Vec<usize> = member
                .indices_for_call_in(sub_args, dialect, ArgRole::ParamList)
                .collect();
            super::diagnostics::emit_invalid_formal_parameter_list_diagnostics(
                self,
                sub_args,
                sub_tokens,
                &parameter_indices,
            );
        }
        let Some(statement) = MemberStatement::read(ctx.grammar, &cmd.texts, &cmd.argv, dialect)
        else {
            return;
        };
        match statement.landing() {
            // A type-private `proc name args body` is a procedure in the
            // type's namespace — analyse it as an ordinary proc of that
            // namespace, not a method.
            MemberLanding::Procedure => {
                let mut args = statement.args().to_vec();
                if let Some(name) = statement
                    .member
                    .indices_for_call_in(&args, dialect, ArgRole::Name)
                    .next()
                    .and_then(|index| args.get_mut(index))
                {
                    *name = super::handlers::qualify(ctx.class_qualified, name);
                }
                // No per-argument single-token info is threaded this deep into
                // the snit member dispatcher; `&[]` is the same safe default
                // `resolve_dynamic_word` already falls back to elsewhere (a
                // dynamic type-private proc name still gets a chance to resolve
                // via `fold_interpolation_single`, just not the single-`$var`
                // fast path).
                self.handle_proc_command(
                    statement.keyword(),
                    &args,
                    statement.arg_tokens(),
                    &[],
                    ctx.scope_path,
                );
            }
            MemberLanding::Method(kind) => {
                let seed_vars = if statement.row.receiver == MemberReceiver::TypeObject {
                    type_vars
                } else {
                    instance_vars
                };
                let label = member_label(statement.member, statement.keyword(), statement.args());
                let form = MemberForm {
                    member: statement.member,
                    kind,
                    label: &label,
                    visibility: statement.row.visibility.as_str(),
                };
                self.extract_class_member(
                    statement.args(),
                    statement.arg_tokens(),
                    ctx,
                    seed_vars,
                    &form,
                );
            }
            _ => {}
        }
    }

    /// Analyse one snit method / constructor / etc. body in a method scope
    /// seeded with `seed_vars` (snit's implicit names + declared instance or
    /// type variables) and the method's formal parameters.  The name /
    /// parameter-list / value-var / body word positions all come from
    /// `member`'s registry arg-roles — a body-less member is a no-op.
    fn extract_class_member(
        &mut self,
        args: &[String],
        arg_tokens: &[Token],
        ctx: &mut ClassBodyCtx<'_>,
        seed_vars: &[String],
        form: &MemberForm<'_>,
    ) {
        let MemberForm {
            member,
            kind,
            label,
            visibility,
        } = *form;
        let context = self.analysis_context();
        let mask = Some(context.context().authoring_query());
        let Some(body_idx) = member.indices_for_call_in(args, mask, ArgRole::Body).next() else {
            return;
        };
        let Some(body_text) = args.get(body_idx).cloned() else {
            return;
        };
        let body_tok = arg_tokens.get(body_idx).copied();
        let name_idx = member.indices_for_call_in(args, mask, ArgRole::Name).next();
        let params_idx = member
            .indices_for_call_in(args, mask, ArgRole::ParamList)
            .next();

        // A named member (`method NAME …`) uses its name word; the nameless
        // forms fall back to the caller's synthetic label (`<constructor>`,
        // `<oncget -opt>`, …), or `<body>` when even that is empty.
        let name = name_idx
            .and_then(|i| args.get(i))
            .cloned()
            .unwrap_or_else(|| {
                if label.is_empty() {
                    "<body>".to_string()
                } else {
                    label.to_string()
                }
            });
        // Formal parameters: the parameter-list word, plus any `VarWrite` word
        // (snit 1.x `onconfigure`'s value variable) modelled as a bound local.
        let mut params: Vec<ParamDef> = params_idx
            .and_then(|i| args.get(i))
            .map_or_else(Vec::new, |p| parse_param_list(p, self.word_rules()));
        for i in member.indices_for_call_in(
            args,
            Some(self.analysis_context().context().authoring_query()),
            ArgRole::VarWrite,
        ) {
            if let Some(v) = args.get(i) {
                params.push(ParamDef {
                    name: v.clone(),
                    has_default: false,
                    default_value: None,
                });
            }
        }
        let params_tok = params_idx.and_then(|i| arg_tokens.get(i).copied());

        let zero = Span::new(0, 0);
        let name_span = name_idx
            .and_then(|i| arg_tokens.get(i))
            .or_else(|| arg_tokens.first())
            .map_or(zero, |t| t.span);
        let body_span = body_tok.map_or(name_span, |t| t.span);
        let method_def = MethodDef {
            name: name.clone(),
            params: params.clone(),
            params_computed: false,
            name_span,
            body_span,
            kind: kind.as_str().to_string(),
            is_self_method: false,
            visibility: visibility.to_string(),
            doc: String::new(),
            forward_target: None,
        };
        record_method(ctx.class_def, kind, method_def);

        // Walk the body in a method scope seeded with the params + seed vars,
        // reusing the TclOO method-body walker (it pre-binds the params and the
        // supplied vars as never-warn locals, then analyses the body). snit /
        // itcl members resolve in the type / class namespace, so
        // `oo_global_resolution` stays false here.
        if let Some(bt) = body_tok {
            let mb = CollectedMethodBody {
                name,
                params,
                body_text,
                body_tok: bt,
                params_tok,
                // snit / itcl members are not `TclOO` frames — no
                // `[self class]` fact may be derived from them.
                class_side: true,
            };
            // snit / itcl seed vars are mostly grammar-injected implicits with no
            // source declaration token; an empty span map makes `walk_method_body`
            // fall back to a safe zero-width span (never the body span), so a
            // rename can't overwrite the body.  Precise snit declaration spans
            // are not modelled.
            let no_var_spans = std::collections::HashMap::new();
            self.walk_method_body(
                seed_vars,
                &no_var_spans,
                ctx.class_qualified,
                ctx.scope_path,
                &mb,
                false,
            );
        }
    }

    /// Handle an [incr Tcl] `itcl::class Name { body }` (family `Itcl`),
    /// modelling it as a [`ClassDef`] with method scopes exactly like
    /// `oo::class` / `snit::type`, so `$this method` dispatch and reads of the
    /// instance / `common` variables inside method bodies don't false-fire.
    /// The access modifiers `public` / `protected` / `private` are prefix
    /// wrappers (registry `MemberKind::Wrapper`) and are unwrapped here.
    pub(super) fn handle_itcl_class_command(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) -> bool {
        let Some(grammar) = self
            .definition_grammar(cmd_name)
            .filter(|g| g.family == tcl_registry::definer::DefinerFamily::Itcl)
        else {
            return false;
        };
        if args.len() < 2 || arg_tokens.len() < 2 {
            return false;
        }
        let raw_name = &args[0];
        let body = &args[1];
        // As for snit: a relative itcl class name homes to the namespace
        // current at the call, not the lexical one.
        let ns_prefix = self.command_resolution_namespace(scope_path);
        // Constructed key in, construction-inverse tail out: a colon
        // trim or `rsplit("::")` would collapse a lone-colon name.
        let qualified = super::handlers::qualify(&ns_prefix, raw_name);
        let simple = crate::naming::key_tail(&qualified).to_string();
        let name_span = arg_tokens[0].span;
        // **W314** — the class name has no absolute written form.
        self.emit_w314_no_absolute_name(raw_name, name_span);
        let body_tok = arg_tokens[1];
        let doc = std::mem::take(&mut self.last_comment);
        let mut class = ClassDef {
            name: simple.clone(),
            qualified_name: qualified.clone(),
            name_span,
            body_span: body_tok.span,
            metaclass: cmd_name.to_string(),
            metaclass_provenance: super::types::MetaclassProvenance::Observed,
            doc,
            ..Default::default()
        };
        if !body.is_empty() {
            self.parse_itcl_definition_body(
                body, body_tok, &mut class, &qualified, scope_path, grammar,
            );
        }
        // For `my`-dispatch resolution — see
        // `class_body_spans`'s doc.
        self.result
            .class_body_spans
            .push((qualified.clone(), class.body_span));
        self.result.all_classes.insert(qualified, class.clone());
        let path = scope_path.to_vec();
        if let Some(scope) = scope_at_mut(&mut self.result.global_scope, &path) {
            scope.classes.insert(simple, class);
        }
        true
    }

    /// Handle a `JimClass` definer — `class NAME ?BASES? VARS` — recording the
    /// class as a [`ClassDef`] with its base classes and the instance
    /// variables `VARS` names.
    ///
    /// `VARS` is a dictionary of every instance variable and its initial
    /// value, not a script, so it is read for its keys and never walked as a
    /// body. The class defines no member itself: methods arrive later, through
    /// [`Self::handle_jim_class_member_call`] or a two-word `proc`
    /// ([`Self::record_two_word_proc_member`]).
    pub(super) fn handle_jim_class_command(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) -> bool {
        if !self
            .definition_grammar(cmd_name)
            .is_some_and(|grammar| grammar.family == tcl_registry::definer::DefinerFamily::JimClass)
        {
            return false;
        }
        // The definer's own arity is 2 or 3; any other shape is left to the
        // arity check.
        if !(2..=3).contains(&args.len()) || arg_tokens.len() != args.len() {
            return false;
        }
        let ns_prefix = self.command_resolution_namespace(scope_path);
        let qualified = super::handlers::qualify(&ns_prefix, &args[0]);
        let simple = crate::naming::key_tail(&qualified).to_string();
        let name_span = arg_tokens[0].span;
        // **W314** — the class name has no absolute written form.
        self.emit_w314_no_absolute_name(&args[0], name_span);

        let vars_at = args.len() - 1;
        let rules = self.word_rules();
        let words_of = |text: &str| -> Vec<String> {
            if crate::naming::is_dynamic_word(text) {
                return Vec::new();
            }
            rules
                .split_list(text)
                .map_or_default(|elements| elements.iter().map(ToString::to_string).collect())
        };
        // Only a computed base list leaves the inheritance unknown; a computed
        // variable dictionary names no variables and changes no ancestry.
        let bases_dynamic = args.len() == 3 && crate::naming::is_dynamic_word(&args[1]);
        let superclasses = if args.len() == 3 {
            words_of(&args[1])
        } else {
            Vec::new()
        };
        let variable_words = words_of(&args[vars_at]);
        // A dictionary with a key and no value is an error in `jimsh`; every
        // key is still a variable, so a method body's reads of one add nothing.
        if variable_words.len() % 2 == 1 {
            let span = super::utils::full_word_span(arg_tokens[vars_at], &self.source);
            self.result.diagnostics.push(super::types::Diagnostic::new(
                tcl_core_types::DiagCode::E005,
                span,
                format!(
                    "Wrong argument-count shape for '{cmd_name}': the variable dictionary has \
                     an odd number of elements, so '{}' has no value",
                    variable_words[variable_words.len() - 1]
                ),
                super::types::Severity::Error,
            ));
        }
        let own_variables: Vec<String> = variable_words.into_iter().step_by(2).collect();
        // A derived class's variable dictionary is its bases' merged with its
        // own, so a method body sees every inherited instance variable too.
        let mut variables: Vec<String> = Vec::new();
        for base in &superclasses {
            let Some(base_class) = self
                .resolve_user_class(base)
                .and_then(|base_q| self.result.all_classes.get(&base_q))
            else {
                continue;
            };
            for variable in &base_class.variables {
                if !variables.contains(variable) {
                    variables.push(variable.clone());
                }
            }
        }
        for variable in own_variables {
            if !variables.contains(&variable) {
                variables.push(variable);
            }
        }

        let doc = std::mem::take(&mut self.last_comment);
        let class = ClassDef {
            name: simple,
            qualified_name: qualified.clone(),
            name_span,
            body_span: arg_tokens[vars_at].span,
            metaclass: cmd_name.to_string(),
            metaclass_provenance: super::types::MetaclassProvenance::Observed,
            superclasses,
            variables,
            inheritance_unknown: bases_dynamic,
            doc,
            ..Default::default()
        };
        self.register_defined_class(qualified.clone(), class, scope_path);
        self.adopt_recorded_two_word_procs(&qualified, scope_path);
        true
    }

    /// Adopt the two-word `proc`s already written for the class just defined:
    /// `proc {CLASS member}` before `class CLASS …` is a method of it, since a
    /// class command dispatches through the commands named `CLASS *`.
    fn adopt_recorded_two_word_procs(&mut self, class_q: &str, scope_path: &[usize]) {
        let rules = self.word_rules();
        let mut adopted: Vec<(String, super::types::ProcDef)> = Vec::new();
        for proc in self.result.all_procs.values() {
            if !proc.name.contains(char::is_whitespace) {
                continue;
            }
            let Ok(words) = rules.split_list(&proc.name) else {
                continue;
            };
            let [class_word, member_word] = words.as_slice() else {
                continue;
            };
            if super::class_hierarchy::resolve_written_class_name(
                class_word,
                &self.result.all_classes,
            )
            .as_deref()
                == Some(class_q)
            {
                adopted.push((member_word.to_string(), proc.clone()));
            }
        }
        for (member, proc) in adopted {
            self.add_two_word_member(class_q, &member, &proc, scope_path);
        }
    }

    /// Handle `CLASS member …` where `CLASS` is a `JimClass` class and `member`
    /// is one of its definer's own members (`CLASS method NAME ARGS BODY`),
    /// recording the member on the class and walking its body with the class
    /// variables and the grammar's implicit variables (`self`) bound.
    pub(super) fn handle_jim_class_member_call(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) -> bool {
        // Runs for every command no hook claims, so a document that defines no
        // class asks nothing else. A class this document has not defined has
        // no recorded definer, so only the local class index can answer.
        if self.result.all_classes.is_empty() {
            return false;
        }
        let Some(keyword) = args.first() else {
            return false;
        };
        if arg_tokens.len() != args.len() {
            return false;
        }
        let Some(class_q) =
            super::class_hierarchy::resolve_written_class_name(cmd_name, &self.result.all_classes)
        else {
            return false;
        };
        let Some(grammar) = self
            .class_definer_grammar(&class_q)
            .filter(|grammar| grammar.family == tcl_registry::definer::DefinerFamily::JimClass)
        else {
            return false;
        };
        let Some(member) = grammar.member(keyword) else {
            return false;
        };
        // The class stays indexed while its member body is walked, so a body
        // that names the class (`[CLASS new]`) finds it on either tier.
        let Some(mut class_def) = self.result.all_classes.get(&class_q).cloned() else {
            return false;
        };
        let member_args = &args[1..];
        let member_tokens = &arg_tokens[1..];
        let parameter_indices: Vec<usize> = member
            .indices_for_call_in(
                member_args,
                Some(self.analysis_context().context().authoring_query()),
                ArgRole::ParamList,
            )
            .collect();
        super::diagnostics::emit_invalid_formal_parameter_list_diagnostics(
            self,
            member_args,
            member_tokens,
            &parameter_indices,
        );
        let mut seed_vars = class_def.variables.clone();
        seed_vars.extend(grammar.implicit_vars.iter().map(ToString::to_string));
        let mut ctx = ClassBodyCtx {
            grammar,
            class_def: &mut class_def,
            class_qualified: &class_q,
            scope_path,
        };
        let form = MemberForm {
            member,
            kind: MethodKind::Method,
            label: "",
            visibility: "public",
        };
        self.extract_class_member(member_args, member_tokens, &mut ctx, &seed_vars, &form);
        self.register_defined_class(class_q, class_def, scope_path);
        true
    }

    /// Record a `proc` whose name is the two-element list `{CLASS member}` as a
    /// method of `CLASS` when `CLASS` is a class of a family that stores its
    /// members as two-word commands
    /// ([`tcl_registry::definer::DefinerFamily::members_are_two_word_commands`]).
    ///
    /// The procedure is itself the two-word command `{CLASS member}` — every
    /// dialect defines that — so this only adds the class-side fact. The
    /// method has no class variables and no `self` in its body: a raw
    /// definition is not wrapped by the class command's `method`. A class
    /// written after the `proc` adopts it when the class is defined
    /// ([`Self::adopt_recorded_two_word_procs`]).
    pub(super) fn record_two_word_proc_member(
        &mut self,
        proc_name: &str,
        proc: &super::types::ProcDef,
        scope_path: &[usize],
    ) {
        // Runs for every `proc`; a document with no class has nothing to
        // attach a member to.
        if self.result.all_classes.is_empty() {
            return;
        }
        let Ok(words) = self.word_rules().split_list(proc_name) else {
            return;
        };
        let [class_word, member_word] = words.as_slice() else {
            return;
        };
        let Some(class_q) = super::class_hierarchy::resolve_written_class_name(
            class_word,
            &self.result.all_classes,
        ) else {
            return;
        };
        self.add_two_word_member(&class_q, member_word, proc, scope_path);
    }

    /// Add `proc` to `class_q` as its method `member` when the class's family
    /// stores its members as two-word commands.
    fn add_two_word_member(
        &mut self,
        class_q: &str,
        member: &str,
        proc: &super::types::ProcDef,
        scope_path: &[usize],
    ) {
        if !self
            .class_definer_grammar(class_q)
            .is_some_and(|grammar| grammar.family.members_are_two_word_commands())
        {
            return;
        }
        let Some(mut class_def) = self.result.all_classes.get(class_q).cloned() else {
            return;
        };
        class_def.methods.insert(
            member.to_string(),
            MethodDef {
                name: member.to_string(),
                params: proc.params.clone(),
                params_computed: proc.params_computed,
                name_span: proc.name_span,
                body_span: proc.body_span,
                kind: "method".to_string(),
                is_self_method: false,
                visibility: "public".to_string(),
                doc: proc.doc.clone(),
                forward_target: None,
            },
        );
        self.register_defined_class(class_q.to_string(), class_def, scope_path);
    }

    /// Parse an itcl class body through each statement's registry row: a
    /// superclass relation (`inherit`) → superclasses, declared state
    /// (`variable` / `common`) → the variables in scope, a callable (`method` /
    /// `proc` / `constructor` / `destructor`) → a method scope in the table its
    /// row lands in.  Two passes (so a method can reference any variable
    /// regardless of declaration order); an access modifier is a wrapper whose
    /// shift the row already carries — its member's visibility.
    fn parse_itcl_definition_body(
        &mut self,
        body: &str,
        body_tok: Token,
        class_def: &mut ClassDef,
        class_qualified: &str,
        scope_path: &[usize],
        grammar: &'static DefinitionBodyGrammar,
    ) {
        if body_tok.kind != TokenType::Str {
            return;
        }
        let base_offset = body_tok.span.start() + u32::from(body_tok.content_offset);
        let cmds = crate::segmenter::segment_commands_with_offset_and_config(
            self.text_in_region(body, body_tok),
            base_offset,
            self.lexer_config(),
        );

        // itcl injects `this` (the object's own command) into every method body.
        let implicit_vars = grammar.implicit_vars;
        let mut instance_vars: Vec<String> =
            implicit_vars.iter().map(|s| (*s).to_string()).collect();

        // Pass 1: declared state names (`variable` / `common`, under any
        // access modifier) + the ancestry an `inherit` names — each read off
        // the statement's row.
        let context = self.analysis_context();
        let dialect = Some(context.context().authoring_query());
        for cmd in &cmds {
            if cmd.is_partial || cmd.texts.is_empty() {
                continue;
            }
            // A base class an `inherit` names is a command reference (the same
            // registry-driven path TclOO's `superclass`/`mixin` use), so
            // find-references / go-to-definition / rename reach it across files.
            self.record_member_command_references(grammar, &cmd.texts, &cmd.argv, scope_path);
            let Some(statement) = MemberStatement::read(grammar, &cmd.texts, &cmd.argv, dialect)
            else {
                continue;
            };
            let args = statement.args();
            match statement.landing() {
                // Per-instance and per-type (`common`) state are both in scope
                // in an itcl method body.
                MemberLanding::State(_) => {
                    if let Some(name) = statement
                        .member
                        .indices_for_call_in(args, dialect, ArgRole::VarWrite)
                        .next()
                        .and_then(|i| args.get(i))
                    {
                        instance_vars.push(name.clone());
                    }
                }
                MemberLanding::Relation(RelationSlot::Superclass) => {
                    apply_slot_member(Some(statement.member), args, &mut class_def.superclasses);
                }
                _ => {}
            }
        }
        class_def.variables = instance_vars
            .iter()
            .filter(|v| !implicit_vars.contains(&v.as_str()))
            .cloned()
            .collect();

        // Pass 2: method-bearing members in their own method scopes.
        for cmd in &cmds {
            if cmd.is_partial {
                continue;
            }
            if let Some((keyword, kw_args, kw_toks)) =
                unwrap_wrapper_member(grammar, &cmd.texts, &cmd.argv)
                && let Some(member) = grammar.member(keyword)
            {
                let parameter_indices: Vec<usize> = member
                    .indices_for_call_in(kw_args, dialect, ArgRole::ParamList)
                    .collect();
                super::diagnostics::emit_invalid_formal_parameter_list_diagnostics(
                    self,
                    kw_args,
                    kw_toks,
                    &parameter_indices,
                );
            }
            // Only a body the row lands in a method table is a method scope:
            // `variable` / `common` are declarations (handled in pass 1) even
            // though `variable`'s optional config body carries an
            // `ArgRole::Body` (that body is highlighted by the token walker,
            // not recorded as a method here), and `inherit` carries no body.
            let Some(statement) = MemberStatement::read(grammar, &cmd.texts, &cmd.argv, dialect)
            else {
                continue;
            };
            let MemberLanding::Method(kind) = statement.landing() else {
                continue;
            };
            let label = member_label(statement.member, statement.keyword(), statement.args());
            let mut ctx = ClassBodyCtx {
                grammar,
                class_def,
                class_qualified,
                scope_path,
            };
            let form = MemberForm {
                member: statement.member,
                kind,
                label: &label,
                visibility: statement.row.visibility.as_str(),
            };
            self.extract_class_member(
                statement.args(),
                statement.arg_tokens(),
                &mut ctx,
                &instance_vars,
                &form,
            );
        }
        document_members(class_def, &cmds);
    }

    /// Detect dispatch shape of a user-defined ``unknown`` proc.
    ///
    /// Lowers the proc body to IR, then walks the resulting
    /// top-level [`Statement`]s looking for:
    ///
    /// - `Statement::Switch` whose subject is `$<first_param>` (or
    ///   `${first_param}`) — exact arms become explicit
    ///   dispatch targets; glob/regexp modes flip
    ///   ``has_pattern_dispatch``.  ``string tolower`` /
    ///   ``string toupper`` in the subject sets
    ///   ``case_insensitive``.
    /// - `Statement::Call` / `Statement::Barrier` that chains the original
    ///   handler ([`chains_original_unknown`]) — sets ``chains_original``.
    /// - a call that shells out ([`spawns_process`]) — sets ``has_exec``.
    /// - a call that loads more script ([`loads_external_unit`]) — sets
    ///   ``has_auto_load``.
    ///
    /// Empty bodies set ``empty_stub = true`` and skip the IR
    /// walk.  Lowering failures fall back to the conservative
    /// "fully dynamic" shape (every flag set, no targets) so
    /// downstream W123 emission stays suppressed.
    pub fn extract_unknown_proc_info(
        &mut self,
        body: &str,
        params: &[ParamDef],
    ) -> UnknownProcInfo {
        if body.trim().is_empty() {
            return UnknownProcInfo {
                empty_stub: true,
                ..Default::default()
            };
        }

        let first_param = params
            .first()
            .map_or_else(|| "cmd".to_string(), |p| p.name.clone());

        // Lower to IR.  On panic, be conservative — assume fully
        // dynamic — by returning an ``UnknownProcInfo`` with
        // every dynamic flag set so the W123 emitter suppresses
        // unresolved-command warnings file-wide (the safe
        // direction when we couldn't analyse the handler body).
        let module: Module = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let registry = tcl_registry::CommandRegistry::build_default();
            crate::lowering::lower_to_ir_with_config(
                body,
                &registry,
                tcl_lexer::LexerConfig::for_profile(registry.profile()),
            )
        })) {
            Ok(module) => module,
            Err(_) => {
                return UnknownProcInfo {
                    chains_original: true,
                    case_insensitive: true,
                    has_pattern_dispatch: true,
                    has_exec: true,
                    has_auto_load: true,
                    ..Default::default()
                };
            }
        };

        let mut info = UnknownProcInfo::default();
        // The registry answers which call chains the original handler, which
        // shells out, and which loads more script; fall back to the cached
        // dialect registry when the analyser was built without one (direct
        // handler calls in unit tests).
        let registry: &CommandRegistry = self.registry.as_deref().unwrap_or_else(|| {
            tcl_registry::model::ingress::static_context_for(self.dialect()).commands()
        });

        for stmt in &module.top_level.statements {
            walk_unknown_stmt(stmt, registry, &first_param, &mut info, 0);
        }

        info
    }
}

/// Walk an inline `oo::define Class subcmd ...` form using the selected
/// dialect's member layout. A recognised member option from another dialect
/// is not reinterpreted using the older positional layout.
/// The two dialect facts extracting a member definition needs, carried
/// together because they are read from the same document: the availability
/// point that resolves the member's argument roles, and the word-value rules
/// that split its parameter list.
#[derive(Clone, Copy)]
pub(super) struct MemberDialect<'a> {
    pub(super) surface: Option<SurfaceQuery<'a>>,
    pub(super) rules: WordValueRules,
}

pub(super) fn parse_oo_define_inline_in(
    analyser: &mut Analyser,
    grammar: &DefinitionBodyGrammar,
    (args, arg_tokens): (&[String], &[Token]),
    class_def: &mut ClassDef,
    dialect: Option<SurfaceQuery<'_>>,
    scope_path: &[usize],
) {
    if args.is_empty() {
        return;
    }
    // `oo::define C self { method m … }` is a wrapper's block form spelled as
    // an inline member: read each inner member as the prefix form it stands
    // for, exactly as the braced definition body does (#2597).
    let expanded = expand_wrapper_block_members(
        &analyser.source,
        grammar,
        args,
        arg_tokens,
        analyser.lexer_config(),
    );
    let calls: Vec<(&[String], &[Token])> = expanded.as_ref().map_or_else(
        || vec![(args, arg_tokens)],
        |inner| {
            inner
                .iter()
                .map(|m| (m.texts.as_slice(), m.argv.as_slice()))
                .collect()
        },
    );
    let mut bodies = CollectedDefinitionBodies::default();
    for (args, arg_tokens) in calls {
        apply_inline_member(analyser, grammar, (args, arg_tokens), class_def, dialect);
        let rules = analyser.word_rules();
        bodies.methods.extend(collect_method_body(
            grammar, args, arg_tokens, dialect, rules,
        ));
    }
    collect_class_level_bodies(
        grammar,
        args,
        arg_tokens,
        dialect,
        &mut bodies.accessors,
        &mut bodies.initialisers,
    );
    analyser.walk_definition_bodies(grammar, &[], bodies, None, class_def, scope_path);
}

/// Record one inline member statement (`method NAME ARGS BODY`, `self method
/// …`) into `class_def`, after the registry's option-availability and
/// parameter-list checks.
fn apply_inline_member(
    analyser: &mut Analyser,
    grammar: &DefinitionBodyGrammar,
    (args, arg_tokens): (&[String], &[Token]),
    class_def: &mut ClassDef,
    dialect: Option<SurfaceQuery<'_>>,
) {
    if args
        .first()
        .and_then(|subcmd| grammar.member(subcmd))
        .is_some_and(|member| member.unavailable_option_for(&args[1..], dialect).is_some())
    {
        return;
    }
    if let Some(member) = args.first().and_then(|subcmd| grammar.member(subcmd)) {
        let parameter_indices: Vec<usize> = member
            .indices_for_call_in(&args[1..], dialect, ArgRole::ParamList)
            .collect();
        super::diagnostics::emit_invalid_formal_parameter_list_diagnostics(
            analyser,
            &args[1..],
            arg_tokens.get(1..).unwrap_or(&[]),
            &parameter_indices,
        );
    }
    // Synthesise a single fake "command" matching what the
    // body walker would have produced.
    apply_oo_subcommand_in(
        grammar,
        args,
        arg_tokens,
        class_def,
        MemberDialect {
            surface: dialect,
            rules: analyser.word_rules(),
        },
    );
}

/// Depth cap for [`walk_unknown_stmt`]'s recursion over nested `if`/`for`/
/// `while`/`foreach`/`catch`/`try`/`switch`/`Block`/`UpFrame` bodies —
/// Transitively bounded today via `MAX_LOWER_NEST_DEPTH`
/// (every `Script` this walk sees was built by `crate::lowering`, which
/// already caps its own construction at 256), capped here independently
/// for defence-in-depth and consistency with every other full-tree walker
/// in this crate.
const MAX_UNKNOWN_STMT_WALK_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// Inspect a single IR statement for unknown-proc dispatch
/// markers.
///
/// Recurses through control-flow bodies (`if` clauses, `for` /
/// `while` / `foreach` bodies, `try` / `catch` bodies) so a
/// ``switch`` arm or ``exec`` call buried inside a guard or
/// loop is still detected. `depth` is `stmt`'s own nesting level — see
/// [`MAX_UNKNOWN_STMT_WALK_DEPTH`].
fn walk_unknown_stmt(
    stmt: &Statement,
    registry: &CommandRegistry,
    first_param: &str,
    info: &mut UnknownProcInfo,
    depth: u32,
) {
    if MAX_UNKNOWN_STMT_WALK_DEPTH.exceeded(depth) {
        return;
    }
    match stmt {
        Statement::Switch {
            subject,
            arms,
            mode,
            ..
        } => {
            // Subject reference: ``$first`` or ``${first}``
            // (both forms are checked).
            let dollar = format!("${first_param}");
            let braced = format!("${{{first_param}}}");
            let subject_refs_first = subject.contains(&dollar) || subject.contains(&braced);

            if subject_refs_first {
                if subject.contains("string tolower") || subject.contains("string toupper") {
                    info.case_insensitive = true;
                }
                if *mode == SwitchMode::Exact {
                    for arm in arms {
                        if arm.pattern != "default" {
                            info.dispatch_targets.insert(arm.pattern.clone());
                        }
                    }
                } else {
                    info.has_pattern_dispatch = true;
                }
            }
            // Recurse into arm bodies (a switch arm may contain
            // an exec or auto_load that should still register).
            for arm in arms {
                if let Some(body) = &arm.body {
                    for inner in &body.statements {
                        walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
                    }
                }
            }
        }
        Statement::Call { .. } | Statement::Barrier { .. } => {
            let command = stmt.canonical_command_or_source();
            if chains_original_unknown(registry, command) {
                info.chains_original = true;
            }
            if spawns_process(registry, command) {
                info.has_exec = true;
            }
            if loads_external_unit(registry, command) {
                info.has_auto_load = true;
            }
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            for clause in clauses {
                for inner in &clause.body.statements {
                    walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
                }
            }
            if let Some(body) = else_body {
                for inner in &body.statements {
                    walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
                }
            }
        }
        Statement::For { body, .. }
        | Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. }
        | Statement::Block { body, .. }
        | Statement::UpFrame { body, .. } => {
            for inner in &body.statements {
                walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
            }
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            for inner in &body.statements {
                walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
            }
            for handler in handlers {
                for inner in &handler.body.statements {
                    walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
                }
            }
            if let Some(body) = finally_body {
                for inner in &body.statements {
                    walk_unknown_stmt(inner, registry, first_param, info, depth + 1);
                }
            }
        }
        Statement::AssignConst { .. }
        | Statement::AssignExpr { .. }
        | Statement::AssignValue { .. }
        | Statement::Incr { .. }
        | Statement::ExprEval { .. }
        | Statement::Return { .. } => {}
    }
}

/// Collect the two class-level (non-method) body kinds a definition body
/// can carry: a `property`'s `-get`/`-set` accessor scripts, and an
/// `initialise`/`initialize` block.
///
/// Neither is a method frame, so [`collect_method_body`] — restricted to the
/// four real method-bearing members — does not see them, yet each needs its
/// own scope in the per-body walk. Split out of `parse_oo_definition_body`
/// purely to
/// keep that walker within its line budget.
fn collect_class_level_bodies(
    grammar: &DefinitionBodyGrammar,
    texts: &[String],
    argv: &[Token],
    dialect: Option<SurfaceQuery<'_>>,
    accessor_bodies: &mut Vec<CollectedMethodBody>,
    init_bodies: &mut Vec<CollectedMethodBody>,
) {
    // Written directly in the class body — a wrapped spelling is no
    // class-level script of the class's own.
    let Some(statement) = MemberStatement::read(grammar, texts, argv, dialect)
        .filter(|statement| statement.row.keyword_index == 0)
    else {
        return;
    };
    match statement.landing() {
        MemberLanding::Accessors => collect_property_accessor_bodies(texts, argv, accessor_bodies),
        // A wrapper's block form is an init script too, but its members are
        // read one by one ([`expand_wrapper_block_members`]); only a member
        // of its own runs as the class's init script.
        MemberLanding::InitScript if statement.member.kind == MemberKind::Flat => {
            if let Some(body_idx) = statement.row.body.map(|body| body.0)
                && let (Some(body), Some(tok)) = (texts.get(body_idx), argv.get(body_idx).copied())
                && tok.kind == TokenType::Str
            {
                init_bodies.push(CollectedMethodBody {
                    name: format!("<{}>", statement.keyword()),
                    params: Vec::new(),
                    body_text: body.clone(),
                    body_tok: tok,
                    params_tok: None,
                    // A class-level init script is not a method frame at
                    // all — `self` raises there.
                    class_side: true,
                });
            }
        }
        _ => {}
    }
}

/// One definition-body member command's words with every **statically
/// determined** `{*}` expansion already spliced, or `None` when the command
/// has no expansion the analyser can resolve (the overwhelmingly common
/// case, kept allocation-free).
///
/// Tcl expands `{*}` during parsing, so a `{*}`-marked word whose text is a
/// literal is *not* one word — it is the elements of the list it holds, and
/// the member grammar's fixed argument layout applies to those.  Without
/// this normalisation `constructor {*}{args {…}}` / `method
/// {*}{foo {} {…}}` look one word short of their grammar and the member is
/// dropped entirely, with no diagnostic.  Verified
/// against tclsh 9.0.4 and 8.6.16: both forms define a real, callable
/// member, in the `oo::class create` body *and* the `oo::define` body.
///
/// Only a single **braced** (`Str`) word splices: braces suppress
/// substitution, so its element list is exactly what the runtime sees.  A
/// `{*}` over a variable or command substitution (`{*}[info class
/// definition …]`, the ticklecharts `chart3D` reflection idiom) has no
/// statically-knowable element list and is left verbatim — the member then
/// abstains exactly as before rather than being recorded with invented
/// parameters or a body span pointing at the wrong text.
///
/// Element spans come from the segmenter
/// ([`crate::segmenter::flatten_clause_list_elements_with_config`]), so each spliced
/// word carries its own true source range and downstream consumers
/// (document symbols, `my`-dispatch, hover) get real positions rather than
/// the whole-list span.
/// Expand a wrapper member's bare **script-block** form into the equivalent
/// prefix forms, so one walker handles both spellings of the same declaration.
///
/// `TclOO`'s `self` and `private` are the two members the registry marks
/// [`MemberKind::Wrapper`] *with* `wrapper_block_body`: each takes both
/// `self method NAME ARGS BODY` (prefix) and `self { method NAME ARGS BODY; … }`
/// (block, a definition script evaluated against the class object / with
/// private visibility).  Only the prefix form was ever walked, so every member
/// declared in a block was invisible to the whole analysis — no `ClassDef`
/// entry, hence no document-symbol node, no dispatch arity, and no body walk.
///
/// Returns `Some(calls)` — each `(texts, argv)` being the block's inner command
/// with the wrapper keyword (and its token) spliced back on at index 0 — for a
/// block form, and `None` for everything else, including the prefix form, which
/// the caller already handles as written.
///
/// Oracle, identical on tclsh 9.0.4 and 8.6.16 — the block form declares
/// exactly the same class-side methods the prefix form does:
///
/// ```tcl
/// oo::class create ::C {
///     self { method make {n} {return "made-$n"} ; method other {} {return other} }
///     method inst {} {return inst}
/// }
/// ::C make 7                  ;# -> made-7
/// info class methods ::C      ;# -> inst          (instance side untouched)
/// info object methods ::C     ;# -> other make    (class-object side)
/// oo::class create ::F { superclass ::C }
/// ::F make 1                  ;# -> error: unknown method "make"  (not inherited)
/// ```
///
/// and `export`/`unexport` inside the block act on the class-object side:
/// `oo::class create ::E { self { method hidden {} {…} ; unexport hidden } }`
/// leaves `info object methods ::E` empty while `-all -private` still lists
/// `hidden`.
///
/// Abstains — returning `None`, so the command is walked exactly as it is
/// today — on a dynamic (non-`Str`) block word, which cannot be re-segmented
/// statically, and on any shape carrying words after the block.
fn expand_wrapper_block_members(
    source: &str,
    grammar: &DefinitionBodyGrammar,
    texts: &[String],
    argv: &[Token],
    config: tcl_lexer::LexerConfig,
) -> Option<Vec<ExpandedMember>> {
    use tcl_registry::definer::MemberKind;
    let keyword = texts.first()?;
    let keyword_tok = *argv.first()?;
    let member = grammar.member(keyword)?;
    if member.kind != MemberKind::Wrapper || !member.wrapper_block_body {
        return None;
    }
    // The prefix form — the word after the wrapper is itself a member keyword —
    // is already the spelling the walker consumes; leave it alone.
    let inner_first = texts.get(1)?;
    if grammar.member(inner_first).is_some() {
        return None;
    }
    // This is the wrapper's own fixed one-body layout, not an inner member
    // layout. The recursively spliced member goes back through the
    // profile-aware caller, so a Tcl 9 option cannot be accepted here under
    // Tcl 8.6.
    // `+ 1` because a member's registry arg-role indices are relative to its
    // *arguments*, while `texts`/`argv` still carry the keyword at 0.
    let body_idx = member.indices_for(ArgRole::Body).next()? + 1;
    if texts.len() != body_idx + 1 {
        return None;
    }
    let body_text = texts.get(body_idx)?;
    let body_tok = *argv.get(body_idx)?;
    if body_tok.kind != TokenType::Str {
        return None;
    }
    let base_offset = body_tok.span.start() + u32::from(body_tok.content_offset);
    let cmds =
        crate::segmenter::segment_commands_with_offset_and_config(body_text, base_offset, config);
    let mut out: Vec<ExpandedMember> = Vec::new();
    for cmd in &cmds {
        if cmd.is_partial || cmd.argv.is_empty() {
            continue;
        }
        let spliced = splice_static_member_expansions(source, cmd, config);
        let (inner_texts, inner_argv) = spliced
            .as_ref()
            .map_or((cmd.texts.as_slice(), cmd.argv.as_slice()), |(t, a)| {
                (t.as_slice(), a.as_slice())
            });
        let mut wrapped_texts = Vec::with_capacity(inner_texts.len() + 1);
        wrapped_texts.push(keyword.clone());
        wrapped_texts.extend(inner_texts.iter().cloned());
        let mut wrapped_argv = Vec::with_capacity(inner_argv.len() + 1);
        wrapped_argv.push(keyword_tok);
        wrapped_argv.extend(inner_argv.iter().copied());
        out.push(ExpandedMember {
            texts: wrapped_texts,
            argv: wrapped_argv,
            words_known: !has_unspliceable_expansion(cmd),
        });
    }
    Some(out)
}

/// One inner member call of a wrapper's block form, spelled as the prefix
/// form it stands for ([`expand_wrapper_block_members`]).
struct ExpandedMember {
    texts: Vec<String>,
    argv: Vec<Token>,
    /// No unspliceable `{*}` word: the call's runtime words are these.
    words_known: bool,
}

/// Whether the member statement `texts` names its member by a computed word
/// (`method $m …`, `self method $m …`).
pub(super) fn member_name_is_computed(
    grammar: &DefinitionBodyGrammar,
    texts: &[String],
    dialect: SurfaceQuery<'_>,
) -> bool {
    let mut words = texts;
    while let Some((keyword, args)) = words.split_first() {
        let Some(member) = grammar.member(keyword) else {
            // `self {…}` holds a script of members, each read on its own.
            return crate::naming::is_dynamic_word(keyword)
                && !keyword.contains(char::is_whitespace);
        };
        if member.kind != MemberKind::Wrapper {
            return member
                .indices_for_call_in(args, Some(dialect), ArgRole::Name)
                .any(|index| {
                    args.get(index)
                        .is_some_and(|word| crate::naming::is_dynamic_word(word))
                });
        }
        words = args;
    }
    false
}

/// Whether `member` gives the object another class (`oo::objdefine $o class
/// D`), and with it other methods.
pub(super) fn changes_object_class(member: &MemberSpec, side: TclOoDefinitionSide) -> bool {
    side == TclOoDefinitionSide::Object && member.effect == MemberEffect::Configuration
}

/// Whether the words after a definer's target are a definition the walk
/// cannot read: `oo::define C $body`, `oo::define C "method …"`, or
/// `oo::define C {*}$member`.
pub(super) fn definition_words_are_unread(words: &[String], first: Token) -> bool {
    let Some(word) = words.first() else {
        return false;
    };
    crate::naming::is_dynamic_word(word) && first.kind != TokenType::Str
        || words.len() == 1 && first.kind != TokenType::Str && word.contains(char::is_whitespace)
}

/// Whether `cmd` has a `{*}` word [`splice_static_member_expansions`] would
/// refuse — anything but a single braced literal — so its runtime words are
/// not known.
fn has_unspliceable_expansion(cmd: &crate::segmenter::SegmentedCommand) -> bool {
    cmd.expand_word.as_ref().is_some_and(|expand| {
        expand.iter().enumerate().any(|(i, &e)| {
            e && !(cmd.argv.get(i).is_some_and(|t| t.kind == TokenType::Str)
                && cmd.single_token_word.get(i).copied().unwrap_or(false))
        })
    })
}

fn splice_static_member_expansions(
    source: &str,
    cmd: &crate::segmenter::SegmentedCommand,
    config: tcl_lexer::LexerConfig,
) -> Option<(Vec<String>, Vec<Token>)> {
    let expand = cmd.expand_word.as_ref()?;
    if !expand.iter().any(|&e| e) {
        return None;
    }
    let mut texts: Vec<String> = Vec::with_capacity(cmd.texts.len());
    let mut argv: Vec<Token> = Vec::with_capacity(cmd.argv.len());
    let mut spliced = false;
    for (i, (text, tok)) in cmd.texts.iter().zip(cmd.argv.iter()).enumerate() {
        let is_static_expansion = expand.get(i).copied().unwrap_or(false)
            && tok.kind == TokenType::Str
            && cmd.single_token_word.get(i).copied().unwrap_or(false);
        if is_static_expansion {
            spliced = true;
            for (element, element_tok) in crate::segmenter::flatten_clause_list_elements_with_config(
                source, text, *tok, config,
            ) {
                texts.push(element);
                argv.push(element_tok);
            }
            continue;
        }
        texts.push(text.clone());
        argv.push(*tok);
    }
    spliced.then_some((texts, argv))
}

/// A `TclOO` method body collected during the class-body walk, to be analysed
/// in a [`ScopeKind::Method`] scope once the whole `ClassDef` is populated.
struct CollectedMethodBody {
    /// Method name (`<constructor>` / `<destructor>` for those forms).
    name: String,
    /// Formal parameters (empty for `destructor`).
    params: Vec<ParamDef>,
    /// Inner body text (braces stripped), as `analyse_body` expects.
    body_text: String,
    /// The body word token (carries the absolute span + `content_offset`).
    body_tok: Token,
    /// The raw param-list word token (`{a b}`), used to anchor each formal
    /// parameter's definition span at its name. `None` for
    /// `destructor` (no parameter list).
    params_tok: Option<Token>,
    /// True for a **class-side** member (`classmethod`, `self method`) —
    /// and for any collected body that is not a real instance-side method
    /// invocation frame (class `initialise` scripts, `property` accessor
    /// bodies). Gates [`super::types::Scope::oo_defining_class`]: `[self
    /// class]` *raises* in a class-side frame, so no defining-class fact may
    /// be recorded for one.
    class_side: bool,
}

/// Bodies collected from a definition grammar before their scopes can be
/// walked with the complete class variable set.
#[derive(Default)]
struct CollectedDefinitionBodies {
    methods: Vec<CollectedMethodBody>,
    accessors: Vec<CollectedMethodBody>,
    initialisers: Vec<CollectedMethodBody>,
}

/// Recognise a method-defining statement in a class body and return its body
/// to walk in a fresh [`ScopeKind::Method`] scope.
///
/// Whether the statement opens a method frame is its registry row's answer (a
/// callable landing in a method table), and the member's argument layout —
/// which word is the name, the parameter list, and the recursable body — comes
/// entirely from its registry [`MemberSpec`] arg-roles (never hardcoded
/// indices), so a definer that adds or reshapes a method-bearing member is
/// picked up from the grammar alone.
///
/// A class-level init script (`initialise` / `initialize`, walked in a scope
/// of its own by the caller) and a wrapper's block form are not method frames,
/// even though the grammar marks each as carrying a body. A forward has no
/// body; dynamic (non-braced) bodies are filtered downstream by
/// [`Analyser::walk_method_body`].
fn collect_method_body(
    grammar: &DefinitionBodyGrammar,
    texts: &[String],
    argv: &[Token],
    dialect: Option<SurfaceQuery<'_>>,
    rules: WordValueRules,
) -> Option<CollectedMethodBody> {
    // A wrapped member (`self method …`, `private method …`) is read through
    // its wrapper: its body would otherwise never be walked at all (no internal
    // diagnostics inside a `self method`/`private method` body — confirmed
    // empirically, a deliberately-wrong-arity call inside one drew nothing,
    // while the identical call in a plain `method` body correctly fired). The
    // row's keyword is the wrapped member's own, so the slices below start
    // right after the *effective* keyword either way.
    let statement = MemberStatement::read(grammar, texts, argv, dialect)?;
    if !matches!(statement.landing(), MemberLanding::Method(_)) {
        return None;
    }
    // A member on the class object (`classmethod`, `self method`) runs in a
    // class-side frame, where `[self class]` never answers the written class
    // (tclsh 9.0.4: it raises "method not defined by a class" in a
    // `self method`, and answers the internal `::oo::ObjN:: oo ::delegate`
    // class in a `classmethod`).
    let class_side = statement.row.receiver != MemberReceiver::Instance;
    let (member, keyword, texts, argv) = (
        statement.member,
        statement.keyword(),
        statement.args(),
        statement.arg_tokens(),
    );
    let body_idx = member
        .indices_for_call_in(texts, dialect, ArgRole::Body)
        .next()?;
    let params_idx = member
        .indices_for_call_in(texts, dialect, ArgRole::ParamList)
        .next();
    let name_idx = member
        .indices_for_call_in(texts, dialect, ArgRole::Name)
        .next();

    let body_text = texts.get(body_idx)?.clone();
    let body_tok = *argv.get(body_idx)?;
    // A named member (`method NAME …`) uses its name word; the nameless forms
    // (`constructor` / `destructor`) get a synthetic `<keyword>` name.
    let name = name_idx
        .and_then(|i| texts.get(i))
        .map_or_else(|| format!("<{keyword}>"), String::clone);
    let params = params_idx
        .and_then(|i| texts.get(i))
        .map_or_else(Vec::new, |p| parse_param_list(p, rules));
    let params_tok = params_idx.and_then(|i| argv.get(i).copied());
    Some(CollectedMethodBody {
        name,
        params,
        body_text,
        body_tok,
        params_tok,
        class_side,
    })
}

/// Apply a *retracting* member word (`deletemethod m`, `self renamemethod old
/// new`, `private deletemethod m`) to `side`'s method table: remove every name
/// it retracts, and — for a renaming word — re-record the removed member under
/// the name it **arrives** at.
///
/// Which member words retract, and *which of their arguments* they retract or
/// re-key, is registry data ([`MemberSpec::retraction`] /
/// [`tcl_registry::definer::MemberRetraction::split`]), never a keyword matched
/// here — the sibling
/// [`MemberRefKind::Method`] members (`export` / `unexport` / `filter`) name a
/// method without removing it and must not retract.
///
/// `arg_tokens` is the *same slice* as `names`, word for word: the arrival
/// name's own token is the synthetic declaration site the moved member gets
/// (see below), so it has to be reachable from the index the registry hands
/// back.
///
/// # The rename really moves the member
///
/// `renamemethod old new` is not a deletion — it is a move, and the destination
/// is a fully dispatchable member carrying the *source's* body, parameters and
/// visibility. Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
///
/// ```tcl
/// oo::class create ::R1 { method old {} { return OLDBODY } ; renamemethod old new }
/// info class methods ::R1              ;# -> new
/// [::R1 new] new                       ;# -> OLDBODY            (the old body runs)
/// info class definition ::R1 new       ;# -> {} { return OLDBODY }
/// oo::class create ::R4 { method Priv {} {…} ; renamemethod Priv pub }
/// info class methods ::R4              ;# -> (empty)   `pub` is still UNexported…
/// info class methods ::R4 -private     ;# -> pub       …because `Priv` was
/// oo::class create ::R5 { method low {} {…} ; renamemethod low Up }
/// info class methods ::R5              ;# -> Up        …and `Up` is still exported
/// ```
///
/// so the moved [`MethodDef`] keeps its `visibility` verbatim — the family's
/// name-based default (`[a-z]*` is exported for `TclOO`) is applied when a
/// member is *(re)declared*, never when one is renamed. Its `body_span` also
/// stays pointing at the original body, which is the only real body there is;
/// only `name` and `name_span` move, the latter onto the `renamemethod` call's
/// own destination word — the natural go-to-definition target for a member
/// whose sole textual mention of the new name is right there.
///
/// # Definition-aborting shapes
///
/// Real Tcl aborts the *whole* definition — no class is created at all — when a
/// retracting word names a member that does not exist on its own side, or
/// renames onto a name that side already holds. Each is recorded as a
/// [`DefinitionAbort`] for the class handlers to turn into a `W315`; the
/// partial class is still built, so navigation degrades rather than vanishing.
/// This is the one site that can detect them, because it is the only place that
/// knows the side's table state *at the point the word runs* — which is exactly
/// the granularity real Tcl uses (`method a ; method b ; deletemethod b ;
/// renamemethod a b` is legal, and leaves `b`).
///
/// # Tombstones for what this record cannot see
///
/// A name this record does **not** declare leaves a *tombstone* in
/// [`ClassDef::retracted_members`] instead: that is the cross-document shape —
/// `oo::class create ::C { method m … }` in one file, `oo::define ::C {
/// deletemethod m }` in another — where the second file's `via_define` stub has
/// nothing local to remove, and dropping the retraction on the floor leaves the
/// workspace advertising a method that sourcing the extension deletes.
/// A retraction of a member the same document declares needs no
/// tombstone: it removed the entry outright, the order within one body is known,
/// and exporting it would wrongly cancel a *different* document's redeclaration
/// of the name, which no ordering evidence supports.
///
/// Tombstone and abort are the same fact read under different knowledge, so
/// they are mutually exclusive by construction: whether this record is a
/// cross-file stub is not knowable here, so *both* are recorded and the class
/// handler — which does know ([`ClassDef::via_define`]) — keeps exactly one.
fn retract_named_members(
    member: &MemberSpec,
    names: &[String],
    arg_tokens: &[Token],
    class_def: &mut ClassDef,
    side: MemberSide,
) {
    let Some(retraction) = member.retraction else {
        return;
    };
    let words = retraction.split(names);
    // The name the retracted member re-appears under, with the word whose span
    // becomes its synthetic declaration site. A dynamic destination
    // (`renamemethod old $new`) names nothing statically, so the move abstains
    // and the source is simply retracted — a false negative, the direction this
    // campaign abstains toward.
    let arrival = words
        .arrives_at
        .and_then(|i| Some((names.get(i)?, *arg_tokens.get(i)?)))
        .filter(|(name, tok)| !has_substitution(name, tok));
    for (i, name) in words.retracted.iter().enumerate() {
        let tok = arg_tokens.get(i).copied();
        // A dynamic source name (`deletemethod $m`) resolves to nothing
        // statically: it may or may not name a live member, so neither the
        // removal, the tombstone, nor the abort has evidence behind it.
        if tok.is_some_and(|t| has_substitution(name, &t)) {
            continue;
        }
        let Some(removed) = side.table(class_def).remove(name) else {
            // Nothing local to remove: the cross-file stub shape.  The
            // tombstone carries the *arrival* too when the retracting word was
            // a move — the stub has no `MethodDef` to re-key, so
            // recording where the member goes is the only way the workspace
            // join can put it there.  Its own arrival word is the synthetic
            // declaration site, exactly as it is for a same-file move.
            class_def
                .retracted_members
                .push(crate::analyser::types::MemberRetractionRecord {
                    member: name.clone(),
                    side,
                    arrival: arrival.map(|(new_name, _)| new_name.clone()),
                    arrival_span: arrival.map(|(_, tok)| tok.span),
                });
            if let Some(tok) = tok {
                class_def.definition_aborts.push(DefinitionAbort {
                    kind: DefinitionAbortKind::MissingMember,
                    member: name.clone(),
                    span: tok.span,
                });
            }
            // Nothing was removed, so there is nothing to move and no
            // destination question to ask: real Tcl fails on the source word
            // first (`renamemethod ghost b` reports `method ghost does not
            // exist`, never `method called b already exists`), and one word
            // earns one report.
            continue;
        };
        let Some((new_name, new_tok)) = arrival else {
            continue;
        };
        // The member state this move runs against, captured with the source
        // already removed and the destination not yet inserted — exactly the
        // table the interpreter reads at this point in the body.
        let moved = RenamedMember {
            source: name.clone(),
            destination: new_name.clone(),
            side,
            destination_span: new_tok.span,
            blocked: side.table(class_def).keys().cloned().collect(),
        };
        // One fold decides both readings of that state: whether the destination
        // actually written aborts the definition (`W315`, below) and whether
        // some *other* name would (the rename gate, which asks the recorded
        // `RenamedMember` the same question). Deciding them in one place is what
        // stops the diagnostic and the gate from drifting apart.
        //
        // A rename real Tcl rejects moves nothing — and rather than let the
        // wreckage take a declaration with it, the source stays under its own
        // name and an existing destination keeps its own body. Both members the
        // author wrote are then still navigable, which is the whole point of
        // recording a class that cannot run.
        if let Some(kind) = moved.abort_if_renamed_to(new_name) {
            class_def.definition_aborts.push(DefinitionAbort {
                kind,
                member: new_name.clone(),
                span: new_tok.span,
            });
            side.table(class_def).insert(name.clone(), removed);
            continue;
        }
        let mut md = removed;
        // Only the identity moves: the body span still points at the one real
        // body, and the visibility is the source's (oracle above), not the
        // destination name's family default.
        md.name.clone_from(new_name);
        md.name_span = new_tok.span;
        side.table(class_def).insert(new_name.clone(), md);
        class_def.renamed_members.push(moved);
    }
}

/// Apply a retracting word to the names that `self forward` gave the class
/// object, and return the words left for [`retract_named_members`].
///
/// A renamed member keeps its visibility: after `self {forward f list;
/// renamemethod f Q}` a call `C Q` runs (tclsh 8.6, 9.0).
fn retract_class_forwards(
    grammar: &DefinitionBodyGrammar,
    (member, names, tokens): (&MemberSpec, &[String], &[Token]),
    class_def: &mut ClassDef,
) -> (Vec<String>, Vec<Token>) {
    let all = || (names.to_vec(), tokens.to_vec());
    let Some(words) = member.retraction.map(|retraction| retraction.split(names)) else {
        return all();
    };
    let is_forward = |class_def: &ClassDef, name: &String| {
        class_def.class_forwards.contains(name) && !class_def.class_methods.contains_key(name)
    };
    let Some(arrival) = words.arrives_at else {
        let gone: Vec<bool> = (names.iter())
            .map(|name| is_forward(class_def, name))
            .collect();
        class_def
            .class_forwards
            .retain(|name| !names.contains(name));
        let left = names.iter().zip(tokens).zip(gone).filter(|(_, gone)| !gone);
        return left
            .map(|((name, token), _)| (name.clone(), *token))
            .unzip();
    };
    let (Some(old), Some(new)) = (words.retracted.first(), names.get(arrival)) else {
        return all();
    };
    let is_taken =
        class_def.class_methods.contains_key(new) || class_def.class_forwards.contains(new);
    if is_taken || !is_forward(class_def, old) {
        return all();
    }
    let exported = !class_def.class_unexports.contains(old)
        && (class_def.class_exports.contains(old) || grammar.member_default_exported(old));
    class_def.class_forwards.retain(|name| name != old);
    if tokens
        .get(arrival)
        .is_some_and(|token| !has_substitution(new, token))
    {
        class_def.class_forwards.push(new.clone());
        let (set, other) = if exported {
            (&mut class_def.class_exports, &mut class_def.class_unexports)
        } else {
            (&mut class_def.class_unexports, &mut class_def.class_exports)
        };
        set.insert(new.clone());
        other.remove(new);
    }
    (Vec::new(), Vec::new())
}

/// Apply a member word's **visibility effect** — `export` / `unexport` — to the
/// members it names, scoped to `side`.
///
/// A no-op for a member carrying no effect: which words set visibility is
/// registry data ([`MemberSpec::visibility_effect`]), never a keyword matched
/// here, exactly as [`MemberSpec::retraction`] decides which words
/// retract. The sibling [`MemberRefKind::Method`] member `filter` names a method
/// and does neither, so it falls through untouched, and a definition grammar for
/// another class system gets the same handling by declaring the effect on its
/// own member word.
///
/// The names also update the class-level visibility sets **of that side** —
/// `exports`/`unexports` for the instance side, `class_exports`/
/// `class_unexports` for the class-object side ([`MemberSide::visibility_sets`]).
/// The pair is what carries the flip across documents: a `via_define` stub
/// declares no member to flip, so without a recorded set a `self unexport m` in
/// one file never reaches another file's class-command dispatch.
/// The two pairs stay strictly apart — `exports`/`unexports` are the
/// *instance*-side record by contract (`workspace_index`'s effective-export
/// union over `instance_method`, `rename_safety`'s "the class declares this
/// name" test), so a class-object-side flip landing there would silently
/// re-state an unrelated instance method's export bit.
///
/// Within a pair the two sets are maintained **mutually exclusive**, because
/// each is a record of the *last* writer for the name and the union consumer
/// reads any `exports` entry as decisive: `method m {} {…} ; export m ;
/// unexport m` must leave `m` in `unexports` alone, or cross-file dispatch would
/// keep advertising a method that `[C new] m` rejects with `unknown method "m"`
/// (tclsh 9.0.4 / 8.6.14).
fn apply_visibility_member(
    member: &MemberSpec,
    names: &[String],
    class_def: &mut ClassDef,
    side: MemberSide,
) {
    let Some(effect) = member.visibility_effect else {
        return;
    };
    let visibility = match effect {
        MemberVisibility::Exported => "public",
        MemberVisibility::Unexported => "unexported",
    };
    let (exports, unexports) = side.visibility_sets(class_def);
    let (set, cleared) = match effect {
        MemberVisibility::Exported => (exports, unexports),
        MemberVisibility::Unexported => (unexports, exports),
    };
    for name in names {
        set.insert(name.clone());
        cleared.remove(name);
    }
    set_member_visibility(class_def, names, visibility, side);
}

/// Fold a relation row into the graph its slot feeds, on the side the row
/// resolved to.
///
/// `superclasses` / `mixins` feed the class-hierarchy graph (inherited
/// methods, MRO).  The navigable *references* to those base classes are
/// recorded separately as `command_invocations` by
/// `record_member_command_references`, so no per-name span is kept here.
/// A class object's own ancestry is not the class's (`self mixin M` mixes
/// into the class object, which no instance inherits), so a class-side
/// superclass or mixin row lands in the class object's own list
/// ([`ClassDef::class_object_relations`]), never the class's.
///
/// The two filter slots are separate slots that intercept different
/// dispatches (see [`ClassDef::filters`] and [`ClassDef::class_filters`] for
/// the oracle), so a `filter` call lands in the slot of the side its wrapper
/// put it on, never in one flat list: `self filter f` fills the class
/// object's own filter slot, which intercepts dispatches on the *class
/// command* (`::B cls`, and even `::B new`) while leaving instances unfiltered
/// — `info object filters ::B` -> `f`, `info class filters ::B` -> empty, on
/// tclsh 9.0.4 and 8.6.14 alike — and `private filter s` fills the
/// *instance* slot (`info class filters`, tclsh 9.0.4; `private` does not
/// exist on 8.6).
///
/// What the word does to the slot is registry data ([`MemberSpec::slot`]):
/// `filter a; filter b` leaves both live (`-append` default — tclsh 9.0.4 /
/// 8.6.16: `info class filters` → `a b`), `superclass` / `mixin` replace
/// (`-set` default — tclsh 9.0.4: `superclass A` then `superclass -append B`
/// → `::A ::B`), and the explicit operations fold through
/// [`tcl_registry::definer::SlotSpec::apply`] — the same fold every slot
/// consumer uses, so they cannot diverge.
fn apply_relation_member(
    member: &MemberSpec,
    slot: RelationSlot,
    args: &[String],
    class_def: &mut ClassDef,
    side: MemberSide,
) {
    let list = match (slot, side) {
        (RelationSlot::Superclass, MemberSide::Instance) => &mut class_def.superclasses,
        (RelationSlot::Mixin, MemberSide::Instance) => {
            class_def.mixin_slot = match member.slot {
                Some(slot) => class_def.mixin_slot.after(slot, args, &class_def.mixins),
                None => super::types::MixinSlot::Written,
            };
            &mut class_def.mixins
        }
        (RelationSlot::Filter, side) => side.filter_list(class_def),
        (RelationSlot::Superclass | RelationSlot::Mixin, MemberSide::ClassObject) => {
            &mut class_def.class_object_relations
        }
    };
    apply_slot_member(Some(member), args, list);
}

/// Fold one slot-member call (`filter` / `superclass` / `mixin` /
/// `variable`) into `list` through the member's registry [`SlotSpec`]
/// — the one place the analyser applies slot semantics, so
/// the instance / class-object filter slots, the superclass list, the mixin
/// list, and the declared-variable slot all take the identical fold.
///
/// A member with no slot spec — a relation that is a plain list of class
/// references, like itcl's `inherit`, which takes no operation words — adds
/// the names it lists.
fn apply_slot_member(member: Option<&MemberSpec>, args: &[String], list: &mut Vec<String>) {
    match member.and_then(|m| m.slot) {
        Some(slot) => slot.apply(list, args),
        None => list.extend(args.iter().cloned()),
    }
}

/// The effective default visibility string for a freshly-(re)defined
/// member under `grammar`'s family rule (`"public"` / `"unexported"`).
fn default_visibility(grammar: &DefinitionBodyGrammar, name: &str) -> String {
    if grammar.member_default_exported(name) {
        "public".to_string()
    } else {
        "unexported".to_string()
    }
}

/// The visibility of a newly-declared member, selected by its grammar's
/// optional declaration argument when present and otherwise by the caller's
/// family/wrapper default. No caller needs to parse a member-specific flag.
fn declared_member_visibility(
    member: &MemberSpec,
    args: &[String],
    fallback: String,
    dialect: Option<SurfaceQuery<'_>>,
) -> String {
    member
        .declared_visibility_for_in(args, dialect)
        .map_or(fallback, |visibility| visibility.as_str().to_string())
}

/// Set the recorded visibility of each named member on `side` only to
/// `visibility` — the `export` / `unexport` member effect.
///
/// A name with no recorded member **on that side** is skipped: a later `method`
/// definition re-applies the name default anyway (tclsh 9.0.4-pinned), an
/// export-only stub has no declaration to navigate to, and — pinned on 9.0.4 and
/// 8.6.14 alike — naming a method that exists only on the *other* side really is
/// a no-op in Tcl, so skipping it is the faithful answer, not an abstention.
fn set_member_visibility(
    class_def: &mut ClassDef,
    names: &[String],
    visibility: &str,
    side: MemberSide,
) {
    let table = side.table(class_def);
    for name in names {
        if let Some(md) = table.get_mut(name) {
            md.visibility = visibility.to_string();
        }
    }
}

/// The name that a `forward` statement gives.
fn forward_name<'a>(statement: &MemberStatement<'a>) -> Option<&'a String> {
    let MemberEffect::Forward { name_slot, .. } = statement.row.effect else {
        return None;
    };
    statement.args().get(usize::from(name_slot))
}

/// `oo::define Cls forward name target ...` — records a forward
/// alias as a method, keeping the target command and any prepended
/// arguments (`forward`'s own version of `interp alias` partial
/// application) so a call through the forward can be arity-checked
/// against `target`'s own signature, shifted by the prepended count —
/// see `Analyser::resolve_indirect_call_target`.  Which words are the name and
/// the target is the row's [`MemberEffect::Forward`] slots.
fn apply_oo_forward(
    statement: &MemberStatement<'_>,
    class_def: &mut ClassDef,
    dialect: Option<SurfaceQuery<'_>>,
) {
    let MemberEffect::Forward {
        name_slot,
        prefix_slot,
    } = statement.row.effect
    else {
        return;
    };
    let (args, tokens) = (statement.args(), statement.arg_tokens());
    let (name_slot, prefix_slot) = (usize::from(name_slot), usize::from(prefix_slot));
    if let Some(name) = args.get(name_slot) {
        let span = tokens
            .get(name_slot)
            .map_or(tcl_lexer::Span::new(0, 0), |token| token.span);
        let forward_target = args.get(prefix_slot).map(|target| {
            (
                target.clone(),
                args.get(prefix_slot + 1..).unwrap_or(&[]).to_vec(),
            )
        });
        let md = MethodDef {
            name: name.clone(),
            params: Vec::new(),
            params_computed: false,
            name_span: span,
            body_span: span,
            kind: "forward".to_string(),
            is_self_method: false,
            // A forward is dispatched by the same name rule as a method
            // (C computes `isPublic` identically for both).
            visibility: statement.recorded_visibility(name, dialect),
            doc: String::new(),
            forward_target,
        };
        class_def.methods.insert(md.name.clone(), md);
    }
}

#[cfg(test)]
pub(super) fn apply_oo_subcommand(
    grammar: &DefinitionBodyGrammar,
    texts: &[String],
    argv: &[Token],
    class_def: &mut ClassDef,
) {
    apply_oo_subcommand_in(
        grammar,
        texts,
        argv,
        class_def,
        MemberDialect {
            surface: None,
            rules: WordValueRules::TCL,
        },
    );
}

/// Apply one registry member using the selected dialect's concrete layout.
///
/// The statement's [`MemberRow`] decides everything: its effect says what the
/// member declares ([`member_landing`], the routing the snit and itcl walkers
/// share) and its resolved receiver says which side it lands on. A wrapper's
/// shift is already in that receiver, so `self` and `private` have no arm of
/// their own: `self method` lands among the class methods because its row's
/// receiver is the type object, `private method` among the instance methods
/// with the visibility its shift declares, and the block forms reach here
/// member by member, prefixed with their wrapper by
/// [`expand_wrapper_block_members`]. A statement the registry cannot read
/// records nothing.
///
/// A member word that *removes* the members it names — `deletemethod m`,
/// `renamemethod old new` — and one that flips their visibility — `export`
/// / `unexport` — act on their row's side and nowhere else: written with no
/// wrapper, the **instance** side; under `self`, the class-object side;
/// under `private`, `private`'s own (instance) side, including a member the
/// same block just recorded. Oracle, byte-identical on tclsh 9.0.4 and
/// 8.6.14:
///
/// ```tcl
/// oo::class create ::I1 { method gone {} {…}; method kept {} {…}
///                         deletemethod gone }
/// info class methods ::I1   ;# -> kept
/// oo::class create ::I3 { method old {} {…}; renamemethod old new }
/// info class methods ::I3   ;# -> new          (`old` really is gone)
/// oo::class create ::I4 { method gone {} {…} }
/// oo::define ::I4 { deletemethod gone }
/// info class methods ::I4   ;# -> (empty)
/// oo::class create C { method m {} {…}
///                      self { method m {} {…}; unexport m } }
/// info object methods ::C   ;# -> (empty)     class-side `m` unexported
/// info class methods ::C    ;# -> m           instance side untouched
/// ```
///
/// and `oo::class create E2 { self { method onlyclass {} {…} } }` then
/// `oo::define E2 { unexport onlyclass }` leaves the class-object side's
/// `onlyclass` exported and dispatchable, while `oo::define E { self
/// unexport onlyinst }` naming a method only the *other* side has is a
/// silent no-op, not the hard error `deletemethod` raises.
pub(super) fn apply_oo_subcommand_in(
    grammar: &DefinitionBodyGrammar,
    texts: &[String],
    argv: &[Token],
    class_def: &mut ClassDef,
    dialect: MemberDialect<'_>,
) {
    let Some(statement) = MemberStatement::read(grammar, texts, argv, dialect.surface) else {
        return;
    };
    let Some(side) = member_side(statement.row.receiver) else {
        return;
    };
    let (member, words, tokens) = (statement.member, statement.args(), statement.arg_tokens());
    super::oo_refusals::note_refused_words(
        (member, statement.landing(), side),
        (words, tokens),
        class_def,
        dialect.surface,
    );
    match statement.landing() {
        MemberLanding::Method(kind) => record_declared_method(&statement, kind, class_def, dialect),
        // `class_methods` holds the `classmethod`-kind entries the
        // class-command dispatch reads, so only the name of a class-object
        // forward (`self forward`) is recorded.
        MemberLanding::Forward if side == MemberSide::Instance => {
            apply_oo_forward(&statement, class_def, dialect.surface);
        }
        MemberLanding::Forward => class_def
            .class_forwards
            .extend(forward_name(&statement).cloned()),
        // Additive, not a reset (tclsh9.0-verified: `oo::define Cls
        // variable a b; oo::define Cls variable c` leaves all of `a`, `b`, `c`
        // live simultaneously), because the class `variable` word is a slot
        // whose default operation is `-append` (with dedup — tclsh 9.0.4:
        // `variable a; variable a b` → `a b`); the explicit `-set` / `-clear`
        // / `-remove` operations fold through the same registry fold as every
        // other slot. A class-object variable (`self variable`) is no instance
        // variable of the class.
        MemberLanding::State(_) if side == MemberSide::Instance => {
            if member.slot.is_some() || member.all_args_var {
                apply_slot_member(Some(member), words, &mut class_def.variables);
            } else {
                class_def.variables.extend(
                    member
                        .indices_for_call_in(words, dialect.surface, ArgRole::VarWrite)
                        .filter_map(|index| words.get(index).cloned()),
                );
            }
        }
        MemberLanding::Relation(slot) => {
            apply_relation_member(member, slot, words, class_def, side);
        }
        MemberLanding::Retraction => {
            let (words, tokens) = match side {
                MemberSide::ClassObject => {
                    retract_class_forwards(grammar, (member, words, tokens), class_def)
                }
                MemberSide::Instance => (words.to_vec(), tokens.to_vec()),
            };
            retract_named_members(member, &words, &tokens, class_def, side);
        }
        MemberLanding::Visibility => apply_visibility_member(member, words, class_def, side),
        MemberLanding::Accessors if side == MemberSide::Instance => {
            extract_property_defs(words, tokens, class_def);
        }
        // A class-level init script's body is collected and walked on its
        // own ([`collect_class_level_bodies`]); a procedure, a configuration
        // word and the wrapped spellings of the sided arms above record
        // nothing here.
        _ => {}
    }
}

/// Record a callable member row as the [`MethodDef`] its kind names.
///
/// The name, parameter list and body words come from the member's registry
/// layout ([`extract_method_def_in`]); a nameless member (a constructor or
/// destructor) is recorded under its synthetic `<keyword>` name and anchored on
/// its keyword, where an editor lands for go-to-definition and hover. A method
/// (re)definition takes the visibility its row names — the family's name-based
/// default unless its option word or wrapper says otherwise — discarding any
/// earlier explicit `export`/`unexport` of the name (tclsh 9.0.4-pinned; the
/// rule itself is registry data — `[a-z]*` for `TclOO`).
///
/// A member a receiver-moving wrapper put on the class object (`self method
/// NAME ARGS BODY`, `TclOO`'s own spelling of a class-level method) is tagged
/// `is_self_method`, so the class-command MRO walk in `tcl-lsp-core` knows not
/// to treat it as inherited the way a `classmethod` is (real tclsh: a subclass
/// with no override does not gain a `self method` at all).
fn record_declared_method(
    statement: &MemberStatement<'_>,
    kind: MethodKind,
    class_def: &mut ClassDef,
    dialect: MemberDialect<'_>,
) {
    let synthetic = format!("<{}>", statement.keyword());
    let Some(mut md) = extract_method_def_in(
        statement.member,
        statement.args(),
        statement.arg_tokens(),
        kind.as_str(),
        "public",
        &synthetic,
        dialect,
    ) else {
        return;
    };
    if matches!(
        statement.row.effect,
        MemberEffect::Callable {
            name_slot: None,
            ..
        }
    ) && let Some(keyword) = statement.keyword_token()
    {
        md.name_span = keyword.span;
    }
    md.visibility = statement.recorded_visibility(&md.name, dialect.surface);
    md.is_self_method = kind == MethodKind::ClassMethod && statement.shift().receiver.is_some();
    record_method(class_def, kind, md);
}

/// Extract property definitions from a ``property`` subcommand.
///
/// `property name ?option value …? ?name ?option value …? …?`: each option
/// applies to the name before it (tclsh 9.0.4 / 9.1: `property x y -kind
/// writable` makes `x` readwrite and `y` writable). Option names and kind
/// values are matched by unique prefix, as `Tcl_GetIndexFromObj` does
/// (`-k w` is `-kind writable`). Each property gets a [`PropertyDef`] entry in
/// ``class_def.properties``; one without ``-kind`` is ``"readwrite"``, and
/// a kind that is not a literal, unique prefix of a kind is kept as written
/// so a consumer can tell it is unknown.
///
/// This records only the class-level `PropertyDef` entries; the
/// accessor (`-get` / `-set`) bodies are collected and walked
/// separately by [`collect_property_accessor_bodies`].
fn extract_property_defs(args: &[String], arg_tokens: &[Token], class_def: &mut ClassDef) {
    let zero = Span::new(0, 0);
    let mut current: Option<PropertyDef> = None;
    let flush = |def: Option<PropertyDef>, class_def: &mut ClassDef| {
        if let Some(def) = def {
            class_def.properties.insert(def.name.clone(), def);
        }
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg.starts_with('-') {
            // Every property option takes a value.
            let value = args.get(i + 1);
            if let (Some(def), Some(value)) = (current.as_mut(), value) {
                match resolve_tcloo_property_option(arg.as_bytes()) {
                    Ok(TclOoPropertyOption::Kind) => {
                        def.kind = resolve_tcloo_property_kind(value.as_bytes())
                            .map_or_else(|_| value.clone(), |kind| kind.name().to_owned());
                    }
                    Ok(option @ (TclOoPropertyOption::Get | TclOoPropertyOption::Set)) => {
                        if option == TclOoPropertyOption::Get {
                            def.has_getter = true;
                        } else {
                            def.has_setter = true;
                        }
                        def.accessor_bodies.extend(
                            arg_tokens
                                .get(i + 1)
                                .filter(|token| token.kind == TokenType::Str)
                                .map(|token| token.span),
                        );
                    }
                    Err(_) => {}
                }
            }
            i += 2;
            continue;
        }
        flush(current.take(), class_def);
        current = Some(PropertyDef {
            name: arg.clone(),
            name_span: arg_tokens.get(i).map_or(zero, |t| t.span),
            kind: TclOoPropertyKind::ReadWrite.name().to_owned(),
            has_getter: false,
            has_setter: false,
            accessor_bodies: Vec::new(),
        });
        i += 1;
    }
    flush(current, class_def);
}

/// Collect the `-get` / `-set` accessor bodies of a `property` subcommand as
/// walkable method bodies (named `<get>` / `<set>`).  Only braced (`Str`)
/// bodies are walkable.
fn collect_property_accessor_bodies(
    texts: &[String],
    argv: &[Token],
    out: &mut Vec<CollectedMethodBody>,
) {
    let mut i = 0;
    while i < texts.len() {
        if let Some(opt) = texts[i].strip_prefix('-') {
            // Every property option takes a value; only `-get`/`-set` carry a
            // body to analyse.
            if i + 1 < texts.len() {
                if matches!(opt, "get" | "set")
                    && let Some(tok) = argv.get(i + 1).copied()
                    && tok.kind == TokenType::Str
                {
                    out.push(CollectedMethodBody {
                        name: format!("<{opt}>"),
                        params: Vec::new(),
                        body_text: texts[i + 1].clone(),
                        body_tok: tok,
                        params_tok: None,
                        // Conservative: a `property` accessor body is a
                        // 9.0+ `oo::configurable` surface this analysis has
                        // not pinned `[self class]` behaviour for — abstain
                        // from the defining-class fact rather than guess.
                        class_side: true,
                    });
                }
                i += 2;
                continue;
            }
        }
        i += 1;
    }
}

/// Extract a [`MethodDef`] from a method-shaped member's args.
///
/// The name / parameter-list / body word positions come from `member`'s
/// registry arg-roles (`method NAME PARAMS BODY`, `constructor PARAMS BODY`,
/// `destructor BODY`), never hardcoded indices.  A member with no
/// [`ArgRole::Name`] (constructor / destructor) takes `synthetic_name` as its
/// placeholder.  `args` / `arg_tokens` are the words *after* the member
/// keyword.
///
/// Returns `None` when the argument count is too short (no body word) to match
/// the member's shape.
#[cfg(test)]
fn extract_method_def(
    member: &MemberSpec,
    args: &[String],
    arg_tokens: &[Token],
    kind: &str,
    visibility: &str,
    synthetic_name: &str,
) -> Option<MethodDef> {
    extract_method_def_in(
        member,
        args,
        arg_tokens,
        kind,
        visibility,
        synthetic_name,
        MemberDialect {
            surface: None,
            rules: WordValueRules::TCL,
        },
    )
}

fn extract_method_def_in(
    member: &MemberSpec,
    args: &[String],
    arg_tokens: &[Token],
    kind: &str,
    visibility: &str,
    synthetic_name: &str,
    dialect: MemberDialect<'_>,
) -> Option<MethodDef> {
    let zero = tcl_lexer::Span::new(0, 0);
    let body_idx = member
        .indices_for_call_in(args, dialect.surface, ArgRole::Body)
        .next()?;
    // A body word must be present for the member to be well-formed.
    args.get(body_idx)?;
    let name_idx = member
        .indices_for_call_in(args, dialect.surface, ArgRole::Name)
        .next();
    let params_idx = member
        .indices_for_call_in(args, dialect.surface, ArgRole::ParamList)
        .next();

    let name = name_idx
        .and_then(|i| args.get(i))
        .map_or_else(|| synthetic_name.to_string(), String::clone);
    let params = params_idx
        .and_then(|i| args.get(i))
        .map_or_else(Vec::new, |p| parse_param_list(p, dialect.rules));
    let name_span = name_idx
        .and_then(|i| arg_tokens.get(i))
        .map_or(zero, |t| t.span);
    let body_span = arg_tokens.get(body_idx).map_or(zero, |t| t.span);
    Some(MethodDef {
        name,
        params,
        params_computed: false,
        name_span,
        body_span,
        kind: kind.to_string(),
        // Flipped by the one caller that needs it (`record_declared_method`,
        // for a member a receiver-moving wrapper put on the class object) —
        // every other caller means it literally, so `false` is the
        // correct default here, not just a placeholder.
        is_self_method: false,
        visibility: visibility.to_string(),
        doc: String::new(),
        forward_target: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyser::types::MemberRetractionRecord;

    /// The `TclOO` definition-body grammar the `apply_oo_subcommand` /
    /// `extract_method_def` helpers read their member argument layout from —
    /// the same `&'static` the analyser fetches from the registry at runtime.
    fn tcloo() -> &'static DefinitionBodyGrammar {
        &tcl_registry::definer::TCLOO_GRAMMAR
    }

    fn class() -> ClassDef {
        ClassDef {
            name: "C".to_string(),
            qualified_name: "::C".to_string(),
            name_span: tcl_lexer::Span::new(0, 0),
            body_span: tcl_lexer::Span::new(0, 0),
            ..Default::default()
        }
    }

    /// The `W315` messages an analysis produced, in emission order — the
    /// "this class definition cannot run" reports.
    fn w315_messages(r: &super::super::types::AnalysisResult) -> Vec<String> {
        r.diagnostics
            .iter()
            .filter(|d| d.code == tcl_core_types::DiagCode::W315)
            .map(|d| d.message.clone())
            .collect()
    }

    fn has_w315(r: &super::super::types::AnalysisResult) -> bool {
        !w315_messages(r).is_empty()
    }

    fn tok(span: (u32, u32)) -> Token {
        Token::new(TokenType::Esc, tcl_lexer::Span::new(span.0, span.1))
    }

    fn str_tok(span: (u32, u32)) -> Token {
        Token {
            kind: TokenType::Str,
            span: tcl_lexer::Span::new(span.0, span.1),
            content_offset: 1,
            in_quote: false,
        }
    }

    #[test]
    fn superclass_subcommand_assigns_supers() {
        let mut cd = class();
        let texts: Vec<String> = ["superclass", "::A", "::B"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 10)), tok((11, 14)), tok((15, 18))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert_eq!(cd.superclasses, vec!["::A", "::B"]);
    }

    #[test]
    fn mixin_subcommand_strips_dash_flags() {
        let mut cd = class();
        let texts: Vec<String> = ["mixin", "-append", "::M1", "::M2"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 5)), tok((6, 13)), tok((14, 18)), tok((19, 23))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert_eq!(cd.mixins, vec!["::M1", "::M2"]);
    }

    /// Apply a sequence of definition-body words to one class — the shape
    /// slot folding is about: later words must fold into,
    /// not overwrite, earlier slot state.
    fn apply_words(cd: &mut super::ClassDef, calls: &[&[&str]]) {
        for words in calls {
            let texts: Vec<String> = words.iter().map(|s| (*s).to_string()).collect();
            let argv: Vec<tcl_lexer::Token> = words.iter().map(|_| tok((0, 1))).collect();
            apply_oo_subcommand(tcloo(), &texts, &argv, cd);
        }
    }

    // Slot semantics for filter / superclass / mixin / variable (defaults
    // pinned against tclOODefineCmds.c 9.0.4 and confirmed live on
    // tclsh 9.0.4).

    // TP: `filter a ; filter b` appends — `info class filters` → `a b`,
    // NOT `b` (which is what a last-writer-wins reading would give).
    #[test]
    fn filter_slot_appends_across_calls() {
        let mut cd = class();
        apply_words(&mut cd, &[&["filter", "a"], &["filter", "b"]]);
        assert_eq!(cd.filters, vec!["a", "b"]);
    }

    // TP: the explicit operations fold — `-set` replaces, `-clear` empties,
    // `-prepend` front-inserts (tclsh 9.0.4: `filter a; filter -prepend b`
    // → `b a`), `-remove` deletes.
    #[test]
    fn filter_slot_explicit_operations_fold() {
        let mut cd = class();
        apply_words(&mut cd, &[&["filter", "a", "b"], &["filter", "-set", "x"]]);
        assert_eq!(cd.filters, vec!["x"]);
        apply_words(&mut cd, &[&["filter", "-clear"]]);
        assert!(cd.filters.is_empty());
        apply_words(&mut cd, &[&["filter", "a"], &["filter", "-prepend", "b"]]);
        assert_eq!(cd.filters, vec!["b", "a"]);
        apply_words(&mut cd, &[&["filter", "-remove", "b"]]);
        assert_eq!(cd.filters, vec!["a"]);
    }

    // FP guard: an operation word is recognised at argument 0 only —
    // `filter a -set b` appends three literal items (tclsh 9.0.4), it does
    // not replace the slot with `b`.
    #[test]
    fn filter_slot_op_word_only_recognised_first() {
        let mut cd = class();
        apply_words(&mut cd, &[&["filter", "a", "-set", "b"]]);
        assert_eq!(cd.filters, vec!["a", "-set", "b"]);
    }

    // TP: `superclass` defaults to `-set` (replace) — the common single
    // declaration keeps its meaning — and `-append` extends (tclsh 9.0.4:
    // `superclass A` after `superclass B` → `::B`; `superclass -append A`
    // → `::B ::A`).
    #[test]
    fn superclass_slot_replaces_by_default_and_appends_explicitly() {
        let mut cd = class();
        apply_words(&mut cd, &[&["superclass", "::A"], &["superclass", "::B"]]);
        assert_eq!(cd.superclasses, vec!["::B"]);
        apply_words(&mut cd, &[&["superclass", "-append", "::A"]]);
        assert_eq!(cd.superclasses, vec!["::B", "::A"]);
    }

    // TP: `mixin` defaults to `-set` in 8.6 and 9.0 alike (both C sources
    // forward `--default-operation` to `-set`; tclsh 9.0.4:
    // `mixin M1; mixin M2` → `::M2`).
    #[test]
    fn mixin_slot_replaces_by_default() {
        let mut cd = class();
        apply_words(&mut cd, &[&["mixin", "::M1"], &["mixin", "::M2"]]);
        assert_eq!(cd.mixins, vec!["::M2"]);
    }

    // TP: the class `variable` slot appends with dedup (tclsh 9.0.4:
    // `variable a; variable a b` → `a b`) and folds `-set` / `-remove`.
    #[test]
    fn variable_slot_appends_dedups_and_folds_ops() {
        let mut cd = class();
        apply_words(&mut cd, &[&["variable", "a"], &["variable", "a", "b"]]);
        assert_eq!(cd.variables, vec!["a", "b"]);
        apply_words(&mut cd, &[&["variable", "-remove", "a"]]);
        assert_eq!(cd.variables, vec!["b"]);
        apply_words(&mut cd, &[&["variable", "-set", "c"]]);
        assert_eq!(cd.variables, vec!["c"]);
    }

    // TN: an unknown leading `-op` aborts the whole definition in real Tcl
    // (`unknown method "-bogus"`), so the fold must leave the slot state
    // unchanged rather than record `-bogus`/`x` as filters.
    #[test]
    fn unknown_slot_op_leaves_slot_untouched() {
        let mut cd = class();
        apply_words(&mut cd, &[&["filter", "a"], &["filter", "-bogus", "x"]]);
        assert_eq!(cd.filters, vec!["a"]);
    }

    // TP, full pipeline: the fold carries across definition blocks — the
    // oracle transcript verbatim (tclsh 9.0.4 and 8.6.16, byte-identical):
    //   oo::class create C { filter a; filter b } → info class filters → a b
    //   oo::define C { filter -set x }            →                    → x
    //   oo::define C { filter -clear }            →                    → (empty)
    #[test]
    fn filter_slot_folds_across_oo_define_blocks() {
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { filter a\nfilter b }\n\
             oo::define ::C { filter -set x }\n",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert_eq!(c.filters, vec!["x"]);

        let mut a2 = Analyser::new();
        let r2 = a2.analyse(
            "oo::class create ::C { filter a\nfilter b }\n\
             oo::define ::C { filter -append c }\n",
            "tcl9.0",
        );
        let c2 = r2.all_classes.get("::C").expect("::C recorded");
        assert_eq!(c2.filters, vec!["a", "b", "c"]);
    }

    // The class-object side folds through the same slot spec: `self filter`
    // appends across calls, and never leaks into the instance slot.
    #[test]
    fn class_side_filter_slot_folds_and_stays_sided() {
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { self { filter a }\nself { filter b } }\n",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert_eq!(c.class_filters, vec!["a", "b"]);
        assert!(c.filters.is_empty());
    }

    #[test]
    fn method_subcommand_records_method_def() {
        let mut cd = class();
        let texts: Vec<String> = ["method", "greet", "name", "puts $name"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 6)), tok((7, 12)), tok((13, 17)), str_tok((18, 32))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert!(cd.methods.contains_key("greet"));
        let md = &cd.methods["greet"];
        assert_eq!(md.kind, "method");
        assert_eq!(md.visibility, "public");
    }

    /// Tcl 9's declaration flag sits between a method name and parameter list.
    /// The analyser receives only the generic registry layout and its selected
    /// visibility—not a command-specific option parser.
    #[test]
    fn method_visibility_option_shifts_params_and_sets_visibility() {
        let mut cd = class();
        let texts: Vec<String> = ["method", "internal", "-private", "arg", "puts $arg"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [
            tok((0, 6)),
            tok((7, 15)),
            tok((16, 24)),
            tok((25, 28)),
            str_tok((29, 38)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        let method = cd.methods.get("internal").expect("method recorded");
        assert_eq!(method.visibility, "private");
        assert_eq!(method.params[0].name, "arg");
        assert_eq!(method.body_span, tcl_lexer::Span::new(29, 38));
    }

    #[test]
    fn method_visibility_option_is_profile_gated_without_old_layout_reinterpretation() {
        let src = "oo::class create C { method internal -private {} { return ok } }";
        let mut analyser = Analyser::new();
        let tcl86 = analyser.analyse(src, "tcl8.6").clone();
        assert!(
            tcl86
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_str() == "W002"),
            "Tcl 8.6 must diagnose the Tcl 9 method option: {:?}",
            tcl86.diagnostics
        );
        assert!(
            tcl86
                .all_classes
                .get("::C")
                .is_none_or(|class| !class.methods.contains_key("internal")),
            "the invalid Tcl 8.6 member must not be reinterpreted using a shifted layout"
        );

        let mut analyser = Analyser::new();
        let tcl90 = analyser.analyse(src, "tcl9.0").clone();
        assert_eq!(
            tcl90.all_classes["::C"].methods["internal"].visibility,
            "private"
        );
    }

    #[test]
    fn classmethod_subcommand_records_class_method() {
        let mut cd = class();
        let texts: Vec<String> = ["classmethod", "build", "args", "return $args"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [
            tok((0, 11)),
            tok((12, 17)),
            tok((18, 22)),
            str_tok((23, 38)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert!(cd.class_methods.contains_key("build"));
        assert!(!cd.methods.contains_key("build"));
    }

    #[test]
    fn constructor_appends_to_constructors_list() {
        let mut cd = class();
        let texts: Vec<String> = ["constructor", "args", "puts ctor"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 11)), tok((12, 16)), str_tok((17, 28))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert_eq!(cd.constructors.len(), 1);
        assert_eq!(cd.constructors[0].kind, "constructor");
        assert_eq!(cd.constructors[0].name, "<constructor>");
        // Name span anchors on the `constructor` keyword token
        // (argv[0] = 0..11), not the default (0, 0).
        assert_eq!(cd.constructors[0].name_span, tcl_lexer::Span::new(0, 11));
        // Constructors are not mirrored into the methods map.
        assert!(!cd.methods.contains_key("<constructor>"));
    }

    #[test]
    fn destructor_sets_destructor_field() {
        let mut cd = class();
        let texts: Vec<String> = ["destructor", "puts dtor"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 10)), str_tok((11, 22))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        let dtor = cd.destructor.as_ref().expect("destructor recorded");
        assert_eq!(dtor.kind, "destructor");
        assert_eq!(dtor.name, "<destructor>");
        // Name span anchors on the `destructor` keyword token
        // (argv[0] = 0..10).
        assert_eq!(dtor.name_span, tcl_lexer::Span::new(0, 10));
        assert!(!cd.methods.contains_key("<destructor>"));
    }

    #[test]
    fn forward_records_method_with_forward_kind() {
        let mut cd = class();
        let texts: Vec<String> = ["forward", "delegate", "::other::cmd"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 7)), tok((8, 16)), tok((17, 29))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert!(cd.methods.contains_key("delegate"));
        assert_eq!(cd.methods["delegate"].kind, "forward");
    }

    #[test]
    fn private_method_records_with_private_visibility() {
        let mut cd = class();
        let texts: Vec<String> = ["private", "method", "internal", "args", "puts hi"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [
            tok((0, 7)),
            tok((8, 14)),
            tok((15, 23)),
            tok((24, 28)),
            str_tok((29, 37)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert!(cd.methods.contains_key("internal"));
        assert_eq!(cd.methods["internal"].visibility, "private");
    }

    #[test]
    fn self_method_subcommand_records_class_method_tagged_is_self_method() {
        // TP: `self method NAME ARGS BODY` (TclOO's own spelling of a
        // class-level method, the stock counterpart to ooutil's `classmethod`
        // keyword) must land by its row's type-object receiver, or
        // `class_methods` gains no entry for it. Recorded with
        // `kind: "classmethod"` (both
        // spellings mean "dispatched via the class's own bound command")
        // but tagged `is_self_method` so the class-command MRO walk knows
        // NOT to treat it as inherited the way ooutil's `classmethod` is.
        let mut cd = class();
        let texts: Vec<String> = ["self", "method", "make", "n", "return made"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [
            tok((0, 4)),
            tok((5, 11)),
            tok((12, 16)),
            tok((17, 18)),
            str_tok((19, 30)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert!(!cd.methods.contains_key("make"));
        let md = cd
            .class_methods
            .get("make")
            .expect("recorded as a classmethod");
        assert_eq!(md.kind, "classmethod");
        assert!(md.is_self_method);
        assert_eq!(md.visibility, "public");
    }

    #[test]
    fn self_classmethod_subcommand_also_records_into_class_methods() {
        // TP — the `self classmethod` inner spelling (rarer, but valid:
        // `self` always retargets to the class object regardless of which
        // inner member follows) must resolve identically to `self method`.
        let mut cd = class();
        let texts: Vec<String> = ["self", "classmethod", "build", "args", "return $args"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [
            tok((0, 4)),
            tok((5, 16)),
            tok((17, 22)),
            tok((23, 27)),
            str_tok((28, 43)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        let md = cd
            .class_methods
            .get("build")
            .expect("recorded as a classmethod");
        assert!(md.is_self_method);
    }

    #[test]
    fn self_block_form_is_a_silent_noop_not_a_crash() {
        // FN guard — this helper does not read the `self { method NAME ARGS
        // BODY }` *block* form (nor the symmetric `private` one). It must
        // decline cleanly, never panic on the whole braced blob standing in
        // for an inner keyword.
        let mut cd = class();
        let texts: Vec<String> = ["self", "{ method make {n} { return made } }"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 4)), str_tok((5, 42))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert!(cd.class_methods.is_empty());
        assert!(cd.methods.is_empty());
    }

    #[test]
    fn unrecognised_subcommand_is_silent_noop() {
        let mut cd = class();
        let texts: Vec<String> = ["whatever", "x"].iter().map(|s| (*s).to_string()).collect();
        let argv = [tok((0, 8)), tok((9, 10))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        // No fields populated; no panic.
        assert!(cd.methods.is_empty());
        assert!(cd.superclasses.is_empty());
        assert!(cd.mixins.is_empty());
    }

    #[test]
    fn variable_subcommand_records_class_variables() {
        let mut cd = class();
        let texts: Vec<String> = ["variable", "x", "y"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 8)), tok((9, 10)), tok((11, 12))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert_eq!(cd.variables, vec!["x", "y"]);
    }

    #[test]
    fn a_second_variable_subcommand_accumulates_rather_than_replacing() {
        // TP — the real corpus shape
        // (georgtree_tclopt's ::tclopt::Mpfit) has TWO separate `variable`
        // statements in the same class body (`variable funct m ftol ...`
        // then, separately, `variable Pars`). tclsh9.0-verified: both
        // statements' names are live, simultaneous instance variables —
        // `variable` inside a class body is additive, never a reset (the
        // same "always present in every method" declaration a `variable`
        // command inside a method body itself would make, just issued
        // once for the whole class). A second statement must not silently
        // discard the first's names.
        let mut cd = class();
        apply_oo_subcommand(
            tcloo(),
            &["variable".to_string(), "funct".to_string(), "m".to_string()],
            &[tok((0, 8)), tok((9, 14)), tok((15, 16))],
            &mut cd,
        );
        apply_oo_subcommand(
            tcloo(),
            &["variable".to_string(), "Pars".to_string()],
            &[tok((20, 28)), tok((29, 33))],
            &mut cd,
        );
        assert_eq!(cd.variables, vec!["funct", "m", "Pars"]);
    }

    #[test]
    fn filter_subcommand_records_filters() {
        let mut cd = class();
        let texts: Vec<String> = ["filter", "log", "trace"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [tok((0, 6)), tok((7, 10)), tok((11, 16))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert_eq!(cd.filters, vec!["log", "trace"]);
        // …and only the instance slot: the class object stays unfiltered.
        assert!(cd.class_filters.is_empty(), "{:?}", cd.class_filters);
    }

    #[test]
    fn export_and_unexport_record_sets() {
        let mut cd = class();
        let texts1: Vec<String> = ["export", "foo", "bar"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv1 = [tok((0, 6)), tok((7, 10)), tok((11, 14))];
        apply_oo_subcommand(tcloo(), &texts1, &argv1, &mut cd);
        assert!(cd.exports.contains("foo"));
        assert!(cd.exports.contains("bar"));

        let texts2: Vec<String> = ["unexport", "baz"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv2 = [tok((0, 8)), tok((9, 12))];
        apply_oo_subcommand(tcloo(), &texts2, &argv2, &mut cd);
        assert!(cd.unexports.contains("baz"));
    }

    #[test]
    fn property_subcommand_records_property_def() {
        let mut cd = class();
        let texts: Vec<String> = [
            "property",
            "colour",
            "-kind",
            "readable",
            "-get",
            "return red",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let argv = [
            tok((0, 8)),
            tok((9, 15)),
            tok((16, 21)),
            tok((22, 30)),
            tok((31, 35)),
            str_tok((36, 47)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        let pd = cd.properties.get("colour").expect("colour recorded");
        assert_eq!(pd.kind, "readable");
        assert!(pd.has_getter);
        assert!(!pd.has_setter);
    }

    /// `property` is a 9.0 `TclOO` member: under 8.6 it is flagged
    /// disabled-in-dialect (W002), but from 9.0 on it is accepted silently.
    ///
    /// Either way the member is **recorded** — reporting "this needs Tcl
    /// 9.0" must not also break go-to-definition, references, rename, and
    /// document symbols over the code the user wrote, and the whole-command
    /// W002 behaves the same way (it reports a dialect-unavailable command
    /// while the analyser goes on modelling the call).
    #[test]
    fn property_member_is_gated_to_9_0() {
        let src = "oo::class create C {\n    property color\n}\n";
        let mut a86 = Analyser::new();
        let r86 = a86.analyse(src, "tcl8.6");
        assert!(
            r86.diagnostics
                .iter()
                .any(|d| d.code == tcl_core_types::DiagCode::W002),
            "property should be W002 under 8.6",
        );
        assert!(
            r86.all_classes
                .get("::C")
                .is_some_and(|c| c.properties.contains_key("color")),
            "the member is still recorded, so editor features keep working",
        );

        let mut a90 = Analyser::new();
        let r90 = a90.analyse(src, "tcl9.0");
        assert!(
            !r90.diagnostics
                .iter()
                .any(|d| d.code == tcl_core_types::DiagCode::W002),
            "property is available in 9.0",
        );
        assert!(
            r90.all_classes
                .get("::C")
                .is_some_and(|c| c.properties.contains_key("color")),
            "9.0 records the property",
        );
    }

    /// A configurable class answers `configure` for its properties, so that
    /// generated accessor is folded into its known methods even though no
    /// `method` body defines it.  `cget` is **not** generated
    /// (`configurable.n` documents none in 9.0 or 9.1), so it must not be.
    #[test]
    fn configurable_class_knows_configure_but_not_cget() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "oo::configurable create C {\n    property color\n}\n",
                "tcl9.0",
            )
            .clone();
        let known = r.class_hierarchy().known_methods(
            Some(tcl_registry::model::ingress::static_context_for("tcl9.0").commands()),
            "::C",
        );
        assert!(known.contains(&"configure".to_owned()), "{known:?}");
        assert!(!known.contains(&"cget".to_owned()), "{known:?}");
    }

    /// A command reference the analyser records for a class-body member
    /// argument (`superclass`/`mixin`/`inherit`/`forward` target).  `written`
    /// is the token text; `resolved` the qualified command it denotes.
    fn has_cmd_ref(
        r: &crate::analyser::types::AnalysisResult,
        written: &str,
        resolved: &str,
    ) -> bool {
        r.command_invocations.iter().any(|inv| {
            inv.name == written && inv.resolved_qualified_name.as_deref() == Some(resolved)
        })
    }

    // TP: a `superclass ::ns::Base` names the base class — recorded as a
    // command reference so references / go-to-definition / rename reach it.
    #[test]
    fn superclass_records_a_command_reference_to_the_base_class() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  oo::class create Base {}\n  \
                 oo::class create Sub { superclass ::ns::Base }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(
            has_cmd_ref(&r, "::ns::Base", "::ns::Base"),
            "superclass must record a command reference: {:?}",
            r.command_invocations
                .iter()
                .map(|i| &i.name)
                .collect::<Vec<_>>()
        );
    }

    // TP: `mixin ::ns::Role` — the mixed-in class is a command reference.
    #[test]
    fn mixin_records_a_command_reference_to_the_class() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  oo::class create Role {}\n  \
                 oo::class create C { mixin ::ns::Role }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(has_cmd_ref(&r, "::ns::Role", "::ns::Role"));
    }

    // The `forward` target resolves through the member grammar's
    // `ArgRole::CommandName` and records the delegated command.
    #[test]
    fn forward_target_still_records_a_command_reference() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  proc helper {} {}\n  \
                 oo::class create C { forward f ::ns::helper }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(has_cmd_ref(&r, "::ns::helper", "::ns::helper"));
    }

    // TP: a bare `superclass Base` (same namespace) resolves to the enclosing
    // namespace's class — the one-hop call-site resolution, not an ancestor.
    #[test]
    fn bare_superclass_resolves_in_the_class_namespace() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  oo::class create Base {}\n  \
                 oo::class create Sub { superclass Base }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(has_cmd_ref(&r, "Base", "::ns::Base"));
    }

    // TP (itcl): `inherit ::ns::Base` names a base class the same way.
    #[test]
    fn itcl_inherit_records_a_command_reference_to_the_base_class() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "itcl::class ::ns::Base {}\n\
                 itcl::class ::ns::Sub { inherit ::ns::Base }\n",
                "tcl8.6",
            )
            .clone();
        assert!(
            has_cmd_ref(&r, "::ns::Base", "::ns::Base"),
            "itcl inherit must record a command reference: {:?}",
            r.command_invocations
                .iter()
                .map(|i| &i.name)
                .collect::<Vec<_>>()
        );
    }

    // TN: a dynamic base name (`superclass $base`) names no static command —
    // no reference is recorded (nothing to navigate or rename).
    #[test]
    fn dynamic_superclass_records_no_command_reference() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  \
                 oo::class create Sub { superclass $base }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(
            !r.command_invocations
                .iter()
                .any(|inv| inv.name.contains('$')),
            "a dynamic superclass name must not be recorded as a reference"
        );
    }

    // FP guard: `mixin -append ::ns::M` — the `-append` flag is not a class,
    // only `::ns::M` is a reference.
    #[test]
    fn mixin_append_flag_is_not_a_command_reference() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  oo::class create M {}\n  \
                 oo::class create C { mixin -append ::ns::M }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(
            has_cmd_ref(&r, "::ns::M", "::ns::M"),
            "the class is a reference"
        );
        assert!(
            !r.command_invocations
                .iter()
                .any(|inv| inv.name == "-append"),
            "the -append flag must not be recorded as a command reference"
        );
    }

    // TP: the inline `oo::define Sub superclass Base` form (no `{body}` block)
    // records the base-class reference too — the same as the braced body form.
    // (The inline path is separate from the body walk.)
    #[test]
    fn inline_oo_define_superclass_records_a_command_reference() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  oo::class create Base {}\n  \
                 oo::class create Sub {}\n  oo::define Sub superclass ::ns::Base\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(
            has_cmd_ref(&r, "::ns::Base", "::ns::Base"),
            "inline `oo::define … superclass` must record a command reference: {:?}",
            r.command_invocations
                .iter()
                .map(|i| &i.name)
                .collect::<Vec<_>>()
        );
    }

    // TP: a `forward` target may legally begin with `-` (a command named
    // `-foo`).  The `-`-flag filter applies only to class-list members
    // (`mixin -append`), never to the forward command name.
    #[test]
    fn forward_target_beginning_with_dash_is_recorded() {
        let mut a = Analyser::new();
        let r = a
            .analyse(
                "namespace eval ::ns {\n  oo::class create C { forward f -foo }\n}\n",
                "tcl9.0",
            )
            .clone();
        assert!(
            r.command_invocations.iter().any(|inv| inv.name == "-foo"),
            "a hyphen-prefixed forward target must be recorded: {:?}",
            r.command_invocations
                .iter()
                .map(|i| &i.name)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn property_subcommand_with_no_kind_defaults_to_readwrite() {
        let mut cd = class();
        let texts: Vec<String> = ["property", "x"].iter().map(|s| (*s).to_string()).collect();
        let argv = [tok((0, 8)), tok((9, 10))];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        let pd = cd.properties.get("x").expect("x recorded");
        assert_eq!(pd.kind, "readwrite");
        assert!(!pd.has_getter);
        assert!(!pd.has_setter);
    }

    #[test]
    fn property_subcommand_records_multiple_names() {
        let mut cd = class();
        let texts: Vec<String> = ["property", "x", "y", "-kind", "writable"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let argv = [
            tok((0, 8)),
            tok((9, 10)),
            tok((11, 12)),
            tok((13, 18)),
            tok((19, 27)),
        ];
        apply_oo_subcommand(tcloo(), &texts, &argv, &mut cd);
        assert_eq!(cd.properties.len(), 2);
        // An option applies to the name before it (#2608): tclsh 9.0.4 /
        // 9.1 `info class properties R -writable` → `-x -y`, and without
        // `-writable` → `-x`, so `x` stays readwrite.
        assert_eq!(cd.properties["x"].kind, "readwrite");
        assert_eq!(cd.properties["y"].kind, "writable");
    }

    #[test]
    fn extract_method_def_too_few_args_returns_none() {
        // ``method`` with only 1 arg (just the name) — needs 3 (name, params,
        // body), so the grammar's `Body` word at index 2 is absent.
        let member = tcloo().member("method").expect("method is a member");
        let args: Vec<String> = vec!["foo".to_string()];
        let arg_tokens: Vec<Token> = vec![tok((0, 3))];
        let md = extract_method_def(member, &args, &arg_tokens, "method", "public", "");
        assert!(md.is_none());
    }

    fn param(name: &str) -> ParamDef {
        ParamDef {
            name: name.to_string(),
            has_default: false,
            default_value: None,
        }
    }

    /// Depth coverage: `walk_unknown_stmt` recurses once per nested
    /// `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch`/`Block`/`UpFrame`
    /// body, with no depth cap of its own. Transitively bounded to
    /// `MAX_LOWER_NEST_DEPTH`
    /// (256) by the lowering pass today, so this is defence-in-depth /
    /// consistency with every other full-tree walker in this crate, not a
    /// currently-reproducible crash. 1000 levels of *source* nesting is
    /// comfortably past this new cap; the assertion is that
    /// `extract_unknown_proc_info` returns at all, not what it returns.
    /// Spawns its own big-stack thread since the lexer/CST/segmenter
    /// stages upstream of `walk_unknown_stmt`'s own new cap still walk the
    /// full un-truncated source nesting before lowering's cap trims it —
    /// same rationale as `structured::tests::deeply_nested_if_survives_structured_walk`.
    #[test]
    fn extract_unknown_proc_info_survives_deep_nesting() {
        const DEPTH: usize = 1000;
        const STACK_SIZE: usize = 64 * 1024 * 1024;
        let mut body = String::new();
        for _ in 0..DEPTH {
            body.push_str("if {1} {\n");
        }
        body.push_str("exec ls\n");
        for _ in 0..DEPTH {
            body.push_str("}\n");
        }
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let mut a = Analyser::new();
                let _ = a.extract_unknown_proc_info(&body, &[param("cmd"), param("args")]);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn extract_unknown_proc_info_empty_body_marks_empty_stub() {
        let mut a = Analyser::new();
        let info = a.extract_unknown_proc_info("", &[param("cmd"), param("args")]);
        assert!(info.empty_stub);
        assert!(info.dispatch_targets.is_empty());
    }

    #[test]
    fn extract_unknown_proc_info_whitespace_body_marks_empty_stub() {
        let mut a = Analyser::new();
        let info = a.extract_unknown_proc_info("   \n  \t ", &[param("cmd"), param("args")]);
        assert!(info.empty_stub);
    }

    #[test]
    fn extract_unknown_proc_info_exact_switch_collects_dispatch_targets() {
        let mut a = Analyser::new();
        let body = r"switch -exact $cmd {
            foo { return 1 }
            bar { return 2 }
            default { return 0 }
        }";
        let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
        assert!(!info.empty_stub);
        assert!(info.dispatch_targets.contains("foo"));
        assert!(info.dispatch_targets.contains("bar"));
        assert!(!info.dispatch_targets.contains("default"));
        assert!(!info.has_pattern_dispatch);
    }

    #[test]
    fn extract_unknown_proc_info_glob_switch_marks_pattern_dispatch() {
        let mut a = Analyser::new();
        let body = r"switch -glob $cmd {
            foo* { return 1 }
            *bar { return 2 }
        }";
        let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
        assert!(info.has_pattern_dispatch);
        assert!(info.dispatch_targets.is_empty());
    }

    #[test]
    fn extract_unknown_proc_info_chains_original_via_known_target() {
        let mut a = Analyser::new();
        let body = r"_original_unknown $cmd $args";
        let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
        assert!(info.chains_original);
    }

    #[test]
    fn extract_unknown_proc_info_detects_exec_call() {
        let mut a = Analyser::new();
        let body = r"exec $cmd {*}$args";
        let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
        assert!(info.has_exec);
    }

    #[test]
    fn extract_unknown_proc_info_detects_auto_load_call() {
        let mut a = Analyser::new();
        let body = r"auto_load $cmd";
        let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
        assert!(info.has_auto_load);
    }

    #[test]
    fn extract_unknown_proc_info_case_insensitive_via_string_tolower() {
        let mut a = Analyser::new();
        let body = r"switch -exact [string tolower $cmd] {
            foo { return 1 }
        }";
        let info = a.extract_unknown_proc_info(body, &[param("cmd"), param("args")]);
        assert!(info.case_insensitive);
        assert!(info.dispatch_targets.contains("foo"));
    }

    #[test]
    fn extract_unknown_proc_info_no_first_param_defaults_to_cmd() {
        // Empty params list — the helper should fall back to
        // ``"cmd"`` as the dispatch-subject variable name.
        let mut a = Analyser::new();
        let body = r"switch -exact $cmd { foo { return 1 } }";
        let info = a.extract_unknown_proc_info(body, &[]);
        assert!(info.dispatch_targets.contains("foo"));
    }

    // The `self { … }` / `private { … }` block forms.

    #[test]
    fn self_block_form_records_every_member_as_a_class_method() {
        // TP. Oracle (tclsh 9.0.4 / 8.6.16, identical):
        //   oo::class create ::C {
        //       self { method make {n} {…} ; method other {} {…} }
        //       method inst {} {…}
        //   }
        //   ::C make 7               -> made-7
        //   info object methods ::C  -> other make   (class-object side)
        //   info class methods ::C   -> inst         (instance side)
        //   oo::class create ::F {superclass ::C} ; ::F make 1
        //                            -> error: unknown method "make"
        // i.e. exactly what the `self method …` prefix form declares — which
        // is why both spellings land on the same recording path.
        let src = "oo::class create ::C {\n\
                   self {\n\
                   method make {n} { return $n }\n\
                   method other {} { return other }\n\
                   }\n\
                   method inst {} { return inst }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        for name in ["make", "other"] {
            let md = c
                .class_methods
                .get(name)
                .unwrap_or_else(|| panic!("`{name}` must record as a class method"));
            assert_eq!(md.kind, "classmethod");
            assert!(
                md.is_self_method,
                "`self`-scoped members are not inherited by subclasses",
            );
            assert_eq!(md.visibility, "public");
        }
        // The instance side is untouched — `inst` stays an instance method and
        // the block's members never leak into it.
        assert!(c.methods.contains_key("inst"));
        assert!(!c.methods.contains_key("make"));
        assert!(!c.methods.contains_key("other"));
    }

    #[test]
    fn self_block_form_records_through_oo_define_too() {
        // TP. Same block, reached through `oo::define` rather than the class
        // creation body (oracle: `oo::define ::D { self { method mk {} {…} } }`
        // → `info object methods ::D` is `mk`).
        let src = "oo::class create ::D {}\n\
                   oo::define ::D {\n\
                   self {\n\
                   method mk {} { return dmk }\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::D").expect("::D recorded");
        assert!(c.class_methods.contains_key("mk"));
    }

    #[test]
    fn inline_self_block_records_class_methods_2597() {
        // TP (#2597). `oo::define C self { method make … }` — the block is the
        // inline spelling of the wrapper's block form. Oracle (tclsh 9.0.4 /
        // 8.6.18): `oo::class create C {}; oo::define C self { method make {}
        // { return 1 } }; C make` -> 1.
        let src = "oo::class create ::C {}\n\
                   oo::define ::C self {\n\
                   method make {} { return 1 }\n\
                   method other {} { return 2 }\n\
                   }\n\
                   ::C make";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        for name in ["make", "other"] {
            let md = c
                .class_methods
                .get(name)
                .unwrap_or_else(|| panic!("`{name}` must record as a class method"));
            assert!(md.is_self_method);
        }
        assert!(c.methods.is_empty(), "instance side untouched");
    }

    #[test]
    fn self_block_scoped_unexport_flips_the_class_side() {
        // TP. Oracle: `oo::class create ::E { self { method
        // hidden {} {…} ; unexport hidden } }` leaves `info object methods
        // ::E` empty while `-all -private` still lists `hidden`, and
        // `::E hidden` errors "unknown method" — so the block's `unexport`
        // really does apply to the class-object side. The member is recorded
        // *and* now carries the visibility the block gave it.
        let src = "oo::class create ::E {\n\
                   self {\n\
                   method hidden {} { return h }\n\
                   unexport hidden\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::E").expect("::E recorded");
        assert!(c.class_methods.contains_key("hidden"));
        assert_eq!(c.class_methods["hidden"].visibility, "unexported");
    }

    #[test]
    fn self_scoped_unexport_leaves_a_same_named_instance_method_alone() {
        // TN — block and prefix spellings both.
        // Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
        //   oo::class create C { method m {} {return inst-m}
        //                        self { method m {} {return class-m}
        //                               unexport m } }
        //   info object methods ::C  ->            (class side unexported)
        //   info class methods ::C   -> m          (instance side untouched)
        //   ::C m                    -> unknown method "m"
        //   [::C new] m              -> inst-m
        for src in [
            "oo::class create ::C {\n\
             method m {} { return inst }\n\
             self {\n\
             method m {} { return class }\n\
             unexport m\n\
             }\n\
             }",
            "oo::class create ::C {\n\
             method m {} { return inst }\n\
             self method m {} { return class }\n\
             self unexport m\n\
             }",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(src, "tcl9.0");
            let c = r.all_classes.get("::C").expect("::C recorded");
            assert_eq!(
                c.class_methods["m"].visibility, "unexported",
                "class side must be flipped",
            );
            assert_eq!(
                c.methods["m"].visibility, "public",
                "instance side must NOT be flipped by a `self`-scoped unexport",
            );
            assert!(
                !c.unexports.contains("m"),
                "the class-level `unexports` set is the instance-side record; a \
                 class-object-side unexport must not enter it",
            );
        }
    }

    #[test]
    fn unwrapped_unexport_leaves_the_class_side_alone() {
        // TN, the mirror direction. Oracle:
        //   oo::class create E2 { self { method onlyclass {} {…} } }
        //   oo::define E2 { unexport onlyclass }
        //   info object methods ::E2 -> onlyclass   (still exported)
        //   ::E2 onlyclass           -> oc          (still dispatches)
        // The unwrapped word acts on the instance side, where the name does
        // not exist — a silent no-op in real Tcl.
        let src = "oo::class create ::E2 {\n\
                   self { method onlyclass {} { return oc } }\n\
                   }\n\
                   oo::define ::E2 { unexport onlyclass }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::E2").expect("::E2 recorded");
        assert_eq!(c.class_methods["onlyclass"].visibility, "public");
    }

    #[test]
    fn cross_side_unexport_is_a_silent_no_op_not_an_error() {
        // TN / oracle-shape pin. Unlike `deletemethod` (a hard error that
        // aborts the definition), naming the *other* side's method in an
        // `export`/`unexport` is accepted and does nothing:
        //   oo::class create E { method onlyinst {} {…} }
        //   oo::define E { self unexport onlyinst }   ;# no error
        //   info class methods ::E  -> onlyinst       (still exported)
        //   [::E new] onlyinst      -> oi
        // so we record no visibility change and — crucially — no member stub.
        let src = "oo::class create ::E3 { method onlyinst {} { return oi } }\n\
                   oo::define ::E3 { self unexport onlyinst }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::E3").expect("::E3 recorded");
        assert_eq!(c.methods["onlyinst"].visibility, "public");
        assert!(!c.class_methods.contains_key("onlyinst"));
    }

    #[test]
    fn self_block_export_reexports_a_class_side_member() {
        // TP, the export half — last explicit state wins.
        // Oracle: `oo::class create H1 { self { method lower {} {…} ;
        // unexport lower ; export lower } }` -> `info object methods ::H1`
        // is `lower` on 9.0.4 and 8.6.14 alike.
        let src = "oo::class create ::H1 {\n\
                   self {\n\
                   method lower {} { return l }\n\
                   unexport lower\n\
                   export lower\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::H1").expect("::H1 recorded");
        assert_eq!(c.class_methods["lower"].visibility, "public");
    }

    #[test]
    fn private_scoped_visibility_members_flip_the_instance_side() {
        // TP, the third routing. `private` is 9.0-only (`invalid command
        // name "private"` on 8.6), and under it a visibility word acts on the
        // instance side exactly as the unwrapped spelling does. Oracle:
        //   oo::class create G1 { method m {} {…}; private { unexport m } }
        //   info class methods ::G1              ->            (unexported)
        //   info class methods ::G1 -all -private -> … m …
        //   oo::class create G3 { method m {} {…}; private export m }
        //   info class methods ::G3              -> m          (exported)
        for (src, want) in [
            (
                "oo::class create ::G1 {\n\
                 method m {} { return m }\n\
                 private { unexport m }\n\
                 }",
                "unexported",
            ),
            (
                "oo::class create ::G2 {\n\
                 method m {} { return m }\n\
                 private unexport m\n\
                 }",
                "unexported",
            ),
            (
                "oo::class create ::G3 {\n\
                 method m {} { return m }\n\
                 private export m\n\
                 }",
                "public",
            ),
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(src, "tcl9.0");
            let c = r
                .all_classes
                .values()
                .find(|c| c.methods.contains_key("m"))
                .expect("class recorded");
            assert_eq!(c.methods["m"].visibility, want, "{src}");
        }
    }

    #[test]
    fn private_block_form_records_instance_methods() {
        // TP, symmetric half — `private` is the other registry member marked
        // wrapper-with-block-body.
        let src = "oo::class create ::P {\n\
                   private {\n\
                   method secret {k} { return $k }\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::P").expect("::P recorded");
        assert_eq!(c.methods["secret"].visibility, "private");
        assert!(!c.class_methods.contains_key("secret"));
    }

    #[test]
    fn self_block_does_not_declare_instance_variables() {
        // TN / abstention boundary. `self { variable x }` declares a variable
        // on the *class object*, not an instance variable of the class — the
        // prefix form (`self variable x`) is not recorded either, and the
        // block form must not start recording it as one.
        let src = "oo::class create ::V {\n\
                   self {\n\
                   variable classlevel\n\
                   }\n\
                   variable instancelevel\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::V").expect("::V recorded");
        assert_eq!(c.variables, vec!["instancelevel".to_string()]);
    }

    #[test]
    fn self_introspection_prefix_is_not_a_block_member() {
        // TN. Inside a *method body*, `self class` is an introspection call,
        // not a definer member. The body is walked as a script (never as a
        // definition body), so nothing here may reach `class_methods`.
        let src = "oo::class create ::W {\n\
                   method whoami {} { return [self class] }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::W").expect("::W recorded");
        assert!(c.methods.contains_key("whoami"));
        assert!(c.class_methods.is_empty(), "{:?}", c.class_methods);
    }

    #[test]
    fn dynamic_self_block_abstains() {
        // Abstention boundary: a non-literal block word cannot be re-segmented
        // statically, so the expansion declines and the class records nothing
        // rather than guessing.
        let src = "set b {method make {n} { return $n }}\n\
                   oo::class create ::Dyn {\n\
                   self $b\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::Dyn").expect("::Dyn recorded");
        assert!(c.class_methods.is_empty(), "{:?}", c.class_methods);
        assert!(c.methods.is_empty(), "{:?}", c.methods);
    }

    #[test]
    fn self_block_destructive_member_drops_the_member_it_deletes() {
        // TP. Oracle (tclsh 9.0.4 / 8.6.16, identical):
        //   oo::class create ::C1 {
        //       self { method gone {} {…} ; method kept {} {…} ; deletemethod gone }
        //   }
        //   info object methods ::C1  ->  kept
        //   ::C1 gone                 ->  unknown method "gone"
        // Retaining `gone` would show a stale document symbol and let
        // navigation resolve a name the interpreter does not have.
        let src = "oo::class create ::C {\n                   self {\n                   method gone {} { return g }\n                   method kept {} { return k }\n                   deletemethod gone\n                   }\n                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(
            !c.class_methods.contains_key("gone"),
            "{:?}",
            c.class_methods
        );
        assert!(c.class_methods.contains_key("kept"));
    }

    #[test]
    fn self_block_renamemethod_moves_the_member_on_the_class_side() {
        // TP, the class-side half. Oracle, byte-identical on tclsh
        // 9.0.4 and 8.6.14:
        //   oo::class create ::R2 { self { method old {} {return CLSOLD}
        //                                  renamemethod old new } }
        //   info object methods ::R2  -> new
        //   ::R2 new                  -> CLSOLD   (shadowing the stock `new`!)
        //   ::R2 old                  -> unknown method
        // The move stays on the wrapper's own side: the instance table is not
        // touched in either direction.
        let src = "oo::class create ::C {\n                   self {\n                   method old {} { return o }\n                   renamemethod old new\n                   }\n                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(
            !c.class_methods.contains_key("old"),
            "{:?}",
            c.class_methods
        );
        let md = c.class_methods.get("new").expect("`new` is a class member");
        assert_eq!(md.name, "new");
        assert!(
            src[md.body_span.start() as usize..md.body_span.end() as usize].contains("return o"),
        );
        assert!(
            c.methods.is_empty(),
            "instance side untouched: {:?}",
            c.methods
        );
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
    }

    #[test]
    fn private_block_destructive_member_drops_the_instance_side_member() {
        // TP, symmetric half. Oracle (9.0 — `private` is a 9.0 member):
        //   oo::class create ::C5 {
        //       private { method secret {} {…} ; method other {} {…} ;
        //                 deletemethod secret }
        //   }
        //   info class methods ::C5 -all -private   ->  no `secret`
        let src = "oo::class create ::C {\n                   private {\n                   method secret {} { return s }\n                   method other {} { return o }\n                   deletemethod secret\n                   }\n                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(!c.methods.contains_key("secret"), "{:?}", c.methods);
        assert!(c.methods.contains_key("other"));
    }

    #[test]
    fn wrapper_block_and_prefix_forms_retract_identically() {
        // The block form is normalised into the prefix form, so both spellings
        // must land on the same result. Oracle for the prefix side:
        //   oo::define ::C7 { self method sgone {} {…} }
        //   info object methods ::C7                  ->  sgone
        //   oo::define ::C7 { self deletemethod sgone }
        //   info object methods ::C7                  ->  (empty)
        let src = "oo::class create ::C {}\n                   oo::define ::C { self method gone {} { return g } }\n                   oo::define ::C { self deletemethod gone }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.class_methods.is_empty(), "{:?}", c.class_methods);
    }

    #[test]
    fn a_retraction_does_not_cross_to_the_other_side() {
        // TN. `self deletemethod` touches only the class-object side. Oracle:
        //   oo::class create ::D { method m {} {return inst}
        //                          self { method m {} {return cls} } }
        //   oo::define ::D { self deletemethod m }
        //   info class methods ::D   ->  m        (instance side survives)
        //   info object methods ::D  ->  (empty)
        //   [::D new] m              ->  inst
        let src = "oo::class create ::D {\n                   method m {} { return inst }\n                   self { method m {} { return cls } }\n                   }\n                   oo::define ::D { self deletemethod m }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::D").expect("::D recorded");
        assert!(c.methods.contains_key("m"), "instance side must survive");
        assert!(!c.class_methods.contains_key("m"), "class side must go");
    }

    #[test]
    fn non_retracting_method_reference_members_keep_their_member() {
        // TN, the discrimination the registry flag exists for: `export`,
        // `unexport`, and `filter` are the sibling `MemberRefKind::Method`
        // members — they *name* a method without removing it, so they must not
        // retract. Oracle:
        //   oo::class create ::A { self { method a {} {…} ; unexport a ; export a } }
        //   info object methods ::A  ->  a   ;  ::A a  ->  1
        //   oo::class create ::B { self { method f {} {…} ; filter f } }
        //   info object methods ::B  ->  f
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::A {\n self {\n method a {} { return 1 }\n unexport a\n export a\n }\n}",
            "tcl9.0",
        );
        assert!(
            r.all_classes["::A"].class_methods.contains_key("a"),
            "export/unexport must not retract",
        );
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::B {\n self {\n method f {} { return 1 }\n filter f\n }\n}",
            "tcl9.0",
        );
        assert!(
            r.all_classes["::B"].class_methods.contains_key("f"),
            "filter must not retract",
        );
    }

    #[test]
    fn a_retracted_member_can_be_redeclared_by_a_later_body() {
        // Source-order guard. Oracle:
        //   oo::class create ::C { method m {} {return 1} }
        //   oo::define ::C { self method m {} {return 2} }
        //   oo::define ::C { self deletemethod m }
        //   oo::define ::C { self method m {} {return 3} }
        //   ::C m        ->  3     (class side, redeclared after the delete)
        //   [::C new] m  ->  1     (instance side, never touched)
        // Retraction happens where the body is walked, so a later declaration
        // wins — it is not a whole-document erasure of the name.
        let src = "oo::class create ::C { method m {} { return 1 } }\n                   oo::define ::C { self method m {} { return 2 } }\n                   oo::define ::C { self deletemethod m }\n                   oo::define ::C { self method m {} { return 3 } }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.class_methods.contains_key("m"), "redeclaration must win");
        assert!(c.methods.contains_key("m"), "instance side untouched");
    }

    #[test]
    fn unwrapped_deletemethod_drops_the_instance_side_member() {
        // TP. An *unwrapped* `deletemethod` — in a class-creation
        // body or an `oo::define` body, with no `self` / `private` wrapper —
        // deletes on the instance side. Oracle, byte-identical on tclsh 9.0.4
        // and 8.6.14:
        //   oo::class create ::I1 { method gone {} {…}; method kept {} {…}
        //                           deletemethod gone }
        //   info class methods ::I1  ->  kept
        //   oo::class create ::I4 { method gone {} {…} }
        //   oo::define ::I4 { deletemethod gone }
        //   info class methods ::I4  ->            (empty)
        for src in [
            "oo::class create ::C {\n\
             method gone {} { return g }\n\
             method kept {} { return k }\n\
             deletemethod gone\n\
             }",
            "oo::class create ::C {\n\
             method gone {} { return g }\n\
             method kept {} { return k }\n\
             }\n\
             oo::define ::C { deletemethod gone }",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(src, "tcl9.0");
            let c = r.all_classes.get("::C").expect("::C recorded");
            assert!(!c.methods.contains_key("gone"), "deleted member retained");
            assert!(c.methods.contains_key("kept"), "sibling member dropped");
        }
    }

    #[test]
    fn unwrapped_renamemethod_moves_the_member_to_the_new_name() {
        // TP. Oracle,
        // byte-identical on tclsh 9.0.4 and 8.6.14:
        //   oo::class create ::I3 { method old {} {return o}; renamemethod old new }
        //   info class methods ::I3        ->  new
        //   [::I3 new] new                 ->  o        (the old body runs)
        //   info class definition ::I3 new ->  {} { return o }
        //   ::I3 old                       ->  unknown method
        // so `new` is a fully navigable member carrying `old`'s body: `old` goes,
        // `new` arrives with the *same* `MethodDef`, its name span moved onto
        // the `renamemethod` call's destination word (the only place the new
        // name is written) and its body span left on the one real body.
        let mut a = Analyser::new();
        let src = "oo::class create ::C { method old {} { return o }\n\
             renamemethod old new }";
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(!c.methods.contains_key("old"));
        let md = c.methods.get("new").expect("`new` is a member");
        assert_eq!(md.name, "new");
        // The name span is the `renamemethod`'s destination word …
        assert_eq!(
            &src[md.name_span.start() as usize..md.name_span.end() as usize],
            "new"
        );
        // … and it is the *second* `new` in the source (the one in the
        // `renamemethod` call), not any earlier text.
        assert!(md.name_span.start() as usize > src.find("renamemethod").expect("call"));
        // … while the body span still points at the original body.
        assert!(
            src[md.body_span.start() as usize..md.body_span.end() as usize].contains("return o"),
            "body span must stay on the original body",
        );
        // A rename is not a (re)declaration, so the family's name-based export
        // default is not re-applied — the source's visibility travels with it.
        assert_eq!(md.visibility, "public");
        // TN: a rename onto a fresh name is a legal order.
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
        // …and the *destination* name leaves no cross-document tombstone: the
        // rename creates `new`, it does not delete it, so another document's
        // `method new` must survive. Registry data decides which arguments a
        // retracting word removes (`MemberRetraction::FirstArgument`).
        assert!(
            !c.retracted_members
                .iter()
                .any(|r| r.member == "new" || r.member == "old"),
            "a locally-declared retraction needs no tombstone: {:?}",
            c.retracted_members,
        );
    }

    // The class-side visibility + filter channels.

    #[test]
    fn self_scoped_visibility_words_fill_the_class_side_sets() {
        // TP. A `self export` / `self unexport` has to leave a
        // record of its own or the flip never travels to another file's
        // class-command dispatch. Oracle, byte-identical on tclsh 9.0.4/8.6.14:
        //   oo::class create ::X { self { method cm {} { return cm } } }
        //   ::X cm                    ;# -> cm
        //   oo::define X { self unexport cm }
        //   ::X cm                    ;# -> unknown method "cm": must be create,
        //                             ;#    destroy or new
        //   info object methods ::X   ;# -> (empty)
        //   info object methods ::X -all -private ;# -> … cm …  (still defined)
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { self { method cm {} { return c } } }\n\
             oo::define ::C { self unexport cm }",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.class_unexports.contains("cm"), "{:?}", c.class_unexports);
        assert!(c.class_exports.is_empty(), "{:?}", c.class_exports);
        assert_eq!(c.class_methods["cm"].visibility, "unexported");
        // …and the instance-side pair — the one every existing consumer reads
        // as the instance record — stays untouched in both directions.
        assert!(c.exports.is_empty(), "{:?}", c.exports);
        assert!(c.unexports.is_empty(), "{:?}", c.unexports);
    }

    #[test]
    fn a_rename_carries_the_sources_visibility_not_the_new_names_default() {
        // CRITICAL pin. A rename is not a (re)declaration, so the
        // family's name-based export default (`[a-z]*` is exported for `TclOO`)
        // is NOT re-applied to the destination — the source's own visibility
        // travels with the body. Both directions, byte-identical on tclsh 9.0.4
        // and 8.6.14:
        //   oo::class create ::R4 { method Priv {} {…} ; renamemethod Priv pub }
        //   info class methods ::R4           ;# -> (empty)   `pub` is UNexported
        //   info class methods ::R4 -private  ;# -> pub       despite the name
        //   [::R4 new] pub                    ;# -> unknown method "pub"
        //   oo::class create ::R5 { method low {} {…} ; renamemethod low Up }
        //   info class methods ::R5           ;# -> Up        still EXPORTED
        //   info class methods ::R5 -private  ;# -> Up        despite the name
        //
        // Applying the destination's default instead would flip both of these
        // the wrong way — offering a `pub` no `$obj pub` can call, and hiding an
        // `Up` that dispatches fine.
        for (src_name, dst_name, want) in [("Priv", "pub", "unexported"), ("low", "Up", "public")] {
            let src = format!(
                "oo::class create ::C {{ method {src_name} {{}} {{ return 1 }}\n\
                 renamemethod {src_name} {dst_name} }}"
            );
            let mut a = Analyser::new();
            let r = a.analyse(&src, "tcl9.0");
            let c = r.all_classes.get("::C").expect("::C recorded");
            assert_eq!(
                c.methods[dst_name].visibility, want,
                "{src_name} -> {dst_name}",
            );
        }
    }

    #[test]
    fn the_class_side_visibility_sets_keep_only_the_last_writer() {
        // The class-side pair takes the identical last-writer-exclusive rule as
        // the instance pair, because the workspace consumer reads any `exports`
        // entry as decisive. Oracle: `oo::class create ::H1 { self { method
        // lower {} {…} ; unexport lower ; export lower } }` leaves
        // `info object methods ::H1` -> lower on 9.0.4 and 8.6.14 alike.
        for (body, exported) in [
            ("unexport m\nexport m", true),
            ("export m\nunexport m", false),
        ] {
            let src = format!(
                "oo::class create ::C {{ self {{ method m {{}} {{ return 1 }}\n{body} }} }}"
            );
            let mut a = Analyser::new();
            let r = a.analyse(&src, "tcl9.0");
            let c = r.all_classes.get("::C").expect("::C recorded");
            let (winner, loser) = if exported {
                (&c.class_exports, &c.class_unexports)
            } else {
                (&c.class_unexports, &c.class_exports)
            };
            assert!(winner.contains("m"), "{body}");
            assert!(
                !loser.contains("m"),
                "{body}: superseded set still holds `m`"
            );
        }
    }

    #[test]
    fn an_unwrapped_visibility_word_never_touches_the_class_side_sets() {
        // TN, the mirror of `a_self_scoped_visibility_word_never_touches_the_
        // instance_sets`. The unwrapped spelling is instance-scoped, so an
        // identically-named class-side member keeps its own state — oracle:
        // `oo::class create E2 { self { method onlyclass {} {…} } }` then
        // `oo::define E2 { unexport onlyclass }` leaves `onlyclass` exported and
        // dispatchable via `::E2 onlyclass` on 9.0.4 and 8.6.14.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { self { method m {} { return c } } }\n\
             oo::define ::C { unexport m }",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.class_exports.is_empty(), "{:?}", c.class_exports);
        assert!(c.class_unexports.is_empty(), "{:?}", c.class_unexports);
        assert_eq!(c.class_methods["m"].visibility, "public");
        // The unwrapped word still records its own (instance-side) intent.
        assert!(c.unexports.contains("m"));
    }

    #[test]
    fn filters_are_sided_by_the_wrapper_they_are_written_under() {
        // TP + TN — `filters` is sided like every other member table. The two
        // slots are genuinely independent in `TclOO` and
        // intercept different dispatches. Oracle, byte-identical on tclsh 9.0.4
        // and 8.6.14:
        //   oo::class create ::A { method real {} {…} ; method logit {args} {…}
        //                          filter logit }
        //   info class filters ::A   ;# -> logit      info object filters ::A -> {}
        //   [::A new] real           ;# logit fires, `self target` -> `::A real`
        //   oo::class create ::B { method inst {} {…}
        //       self { method cls {} {…} ; method logit {args} {…} ; filter logit } }
        //   info object filters ::B  ;# -> logit      info class filters ::B  -> {}
        //   ::B cls                  ;# logit fires, `self target` -> `::B cls`
        //   ::B new                  ;# logit fires too — the constructor path
        //   [::B new] inst           ;# logit does NOT fire
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::A { method real {} { return r }\n\
             method logit {args} { next }\n\
             filter logit }\n\
             oo::class create ::B { method inst {} { return i }\n\
             self { method cls {} { return c }\n\
             method logit {args} { next }\n\
             filter logit } }",
            "tcl9.0",
        );
        let a_cls = r.all_classes.get("::A").expect("::A recorded");
        assert_eq!(a_cls.filters, vec!["logit"]);
        assert!(a_cls.class_filters.is_empty(), "{:?}", a_cls.class_filters);
        let b_cls = r.all_classes.get("::B").expect("::B recorded");
        assert_eq!(b_cls.class_filters, vec!["logit"]);
        assert!(b_cls.filters.is_empty(), "{:?}", b_cls.filters);
    }

    #[test]
    fn a_private_scoped_filter_is_instance_side() {
        // TN for the third spelling: `private` is a *visibility* wrapper over
        // the instance side, not a third side, so its `filter` lands in the
        // instance slot. Oracle (9.0 only — `private` does not exist on 8.6,
        // where the same body fails with `invalid command name "private"`):
        //   oo::class create ::P { private { method s {} {} ; filter s } }
        //   info class filters ::P   ;# -> s
        //   info object filters ::P  ;# -> (empty)
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { private { method s {} { return s }\n\
             filter s } }",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert_eq!(c.filters, vec!["s"]);
        assert!(c.class_filters.is_empty(), "{:?}", c.class_filters);
    }

    #[test]
    fn per_object_visibility_lands_in_object_member_state() {
        // `oo::objdefine $o { unexport m }` really works — oracle, 9.0.4 and
        // 8.6.14 alike:
        //   oo::class create ::C { method m {} {…} } ; set o [::C new]
        //   oo::objdefine $o { unexport m } ; $o m
        //   ;# -> unknown method "m": must be destroy or n
        // The flip lands in the receiver binding's `ObjectMemberState`
        // — the durable per-object home — while the class itself stays
        // untouched, and the throwaway holder never reaches `all_classes`.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method m {} { return m } }\n\
             set o [::C new]\n\
             oo::objdefine $o { unexport m }",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert_eq!(c.methods["m"].visibility, "public");
        assert!(c.unexports.is_empty(), "{:?}", c.unexports);
        assert!(!r.all_classes.contains_key("::@objdefine@::o"));
        let states = r
            .object_member_state
            .get("o")
            .expect("the receiver binding has member state");
        assert_eq!(states.len(), 1, "{states:?}");
        assert!(states[0].unexports.contains("m"), "{states:?}");
        assert!(states[0].exports.is_empty(), "{states:?}");
    }

    #[test]
    fn per_object_export_and_unexport_are_last_writer_exclusive() {
        // The per-object pair keeps the same last-writer-exclusive contract
        // as the class-side pairs: a later `export m` cancels the earlier
        // flip, across blocks of the same binding.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method m {} { return m } }\n\
             set o [::C new]\n\
             oo::objdefine $o { unexport m }\n\
             oo::objdefine $o { export m }",
            "tcl9.0",
        );
        let states = r.object_member_state.get("o").expect("state recorded");
        assert_eq!(states.len(), 1, "one binding: {states:?}");
        assert!(states[0].exports.contains("m"), "{states:?}");
        assert!(!states[0].unexports.contains("m"), "{states:?}");
    }

    #[test]
    fn every_objdefine_block_of_a_binding_records_its_receiver_offset() {
        // PR #2683: a block that declares nothing (`deletemethod`, `filter`)
        // still names the per-object method, so the binding keeps every
        // block's receiver offset, in walk order, for the LSP to locate.
        let src = "oo::object create solo\n\
             oo::objdefine solo { method m {} { next } ; filter m }\n\
             oo::objdefine solo deletemethod m\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let states = r.object_member_state.get("solo").expect("state recorded");
        assert_eq!(states.len(), 1, "{states:?}");
        let expect: Vec<u32> = src
            .match_indices("objdefine solo")
            .map(|(at, _)| u32::try_from(at + "objdefine ".len()).expect("offset"))
            .collect();
        assert_eq!(states[0].block_offsets, expect, "{states:?}");
    }

    #[test]
    fn per_object_cross_block_retraction_folds_and_stays_silent() {
        // The cross-block hazard that kept W315 out of `oo::objdefine`:
        // a second block retracting what the first declared
        // is legal (tclsh 9.0.4 / 8.6.14 both accept it), so the seeded walk
        // must remove the member silently — no W315 — and the folded state
        // must drop it.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C {}\n\
             set o [::C new]\n\
             oo::objdefine $o { method im {} { return i } }\n\
             oo::objdefine $o { deletemethod im }",
            "tcl9.0",
        );
        assert!(w315_messages(&r).is_empty(), "{:?}", r.diagnostics);
        let states = r.object_member_state.get("o").expect("state recorded");
        assert_eq!(states.len(), 1, "{states:?}");
        assert!(
            states[0].methods.is_empty(),
            "the retraction must fold: {states:?}"
        );
    }

    #[test]
    fn a_retraction_of_a_locally_declared_member_leaves_no_tombstone() {
        // TN for the cross-document channel. Within one document the member is
        // removed outright and the order is known, so exporting a tombstone
        // would wrongly cancel a *different* document's redeclaration of the
        // name — no ordering evidence supports that.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method gone {} { return g } }\n\
             oo::define ::C { deletemethod gone }",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(!c.methods.contains_key("gone"));
        assert!(c.retracted_members.is_empty(), "{:?}", c.retracted_members);
    }

    // W315, "this class definition cannot run".

    #[test]
    fn w315_fires_for_every_definition_aborting_retraction() {
        // TP ×4. Real Tcl aborts the whole definition and creates no class at
        // all for each of these — byte-identical on tclsh 9.0.4 and 8.6.14, with
        // `[info object isa class …]` -> 0 in every case:
        //   { deletemethod ghost ; method ghost {} {} }   method ghost does not exist
        //   { self { method cm {} {} } ; deletemethod cm } method cm does not exist
        //   { method a {} {} ; method b {} {} ; renamemethod a b }
        //                                       method called b already exists
        //   { method a {} {} ; renamemethod a a } cannot rename method to itself
        // The message mirrors the interpreter's own text after a fixed preamble.
        for (body, want) in [
            (
                "deletemethod ghost\nmethod ghost {} { return g }",
                "this class definition cannot run: method \"ghost\" does not exist",
            ),
            (
                "self { method cm {} { return c } }\ndeletemethod cm",
                "this class definition cannot run: method \"cm\" does not exist",
            ),
            (
                "method a {} { return a }\nmethod b {} { return b }\nrenamemethod a b",
                "this class definition cannot run: method called \"b\" already exists",
            ),
            (
                "method a {} { return a }\nrenamemethod a a",
                "this class definition cannot run: cannot rename method to itself",
            ),
            // One word earns one report: a rename whose *source* is missing
            // fails on the source in real Tcl (`method ghost does not exist`),
            // never additionally on the destination it never reached.
            (
                "method b {} { return b }\nrenamemethod ghost b",
                "this class definition cannot run: method \"ghost\" does not exist",
            ),
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(&format!("oo::class create ::C {{ {body} }}"), "tcl9.0");
            assert_eq!(w315_messages(&r), vec![want.to_string()], "body: {body}");
            // Navigation resilience: the partial class is still recorded, the
            // same degradation a parse error gets.
            assert!(r.all_classes.contains_key("::C"), "body: {body}");
        }
    }

    #[test]
    fn w315_fires_on_the_class_side_too() {
        // TP, the sided half. A `self deletemethod` of an instance-only member
        // is the same hard error, because the class-object side has no such
        // member: `oo::class create ::E6 { method im {} {} ; self { deletemethod
        // im } }` -> `method im does not exist`, 9.0.4 and 8.6.14 alike. Same
        // for the cross-side rename (`::R3`).
        for body in [
            "method im {} { return i }\nself { deletemethod im }",
            "method im {} { return i }\nself { renamemethod im other }",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(&format!("oo::class create ::C {{ {body} }}"), "tcl9.0");
            assert_eq!(
                w315_messages(&r),
                vec!["this class definition cannot run: method \"im\" does not exist".to_string()],
                "body: {body}",
            );
            // The member the word could not reach survives on its own side.
            assert!(r.all_classes["::C"].methods.contains_key("im"), "{body}");
        }
    }

    // W315 for `oo::objdefine` bodies — possible at all only
    // because the per-object walk is seeded with the binding's cross-block
    // state; every reading demands positive, document-wide evidence.

    #[test]
    fn w315_fires_for_a_per_object_retraction_of_a_never_declared_member() {
        // TP. A per-object retraction reaches only the object's *own* table,
        // never a class member: `oo::objdefine $o { deletemethod ghost }`
        // errors `method ghost does not exist` on 9.0.4 and 8.6.14 alike —
        // even when the class provides `ghost`.  The receiver's construction
        // is in view and nothing in the document declares `ghost`
        // per-object, so the report is evidence-backed.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method ghost {} { return g } }\n\
             set o [::C new]\n\
             oo::objdefine $o { deletemethod ghost }",
            "tcl9.0",
        );
        assert_eq!(
            w315_messages(&r),
            vec!["this object definition cannot run: method \"ghost\" does not exist".to_string()],
        );
    }

    #[test]
    fn w315_fires_for_a_per_object_rename_onto_an_existing_member() {
        // TP, cross-block: the destination's presence comes from an earlier
        // block of the same binding — exactly the state the unseeded walk
        // could not carry.  Oracle: `renamemethod a b` with both per-object
        // -> `method called "b" already exists` (9.0.4 / 8.6.14).
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C {}\n\
             set o [::C new]\n\
             oo::objdefine $o { method a {} { return a }\n method b {} { return b } }\n\
             oo::objdefine $o { renamemethod a b }",
            "tcl9.0",
        );
        assert_eq!(
            w315_messages(&r),
            vec![
                "this object definition cannot run: method called \"b\" already exists".to_string()
            ],
        );
    }

    #[test]
    fn w315_fires_for_a_per_object_rename_to_itself() {
        // TP. `renamemethod x x` errors against *any* table state (present:
        // `cannot rename method to itself`; absent: `method "x" does not
        // exist`), so this one needs no completeness gate at all.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::objdefine $o { method x {} { return x }\n renamemethod x x }",
            "tcl9.0",
        );
        assert_eq!(
            w315_messages(&r),
            vec!["this object definition cannot run: cannot rename method to itself".to_string()],
        );
    }

    #[test]
    fn per_object_w315_abstains_without_the_receivers_construction_in_view() {
        // TN (CRITICAL FP guard). A document that only *extends* an object it
        // never constructs is the per-object analogue of a `via_define` stub:
        // another file may have declared the member per-object, so the
        // retraction is the normal cross-file shape, not an error.
        let mut a = Analyser::new();
        let r = a.analyse("oo::objdefine $o { deletemethod ghost }", "tcl9.0");
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
    }

    #[test]
    fn per_object_w315_abstains_when_any_key_declares_the_member() {
        // TN (CRITICAL FP guard, the alias shape). The handle flowed through
        // a second spelling that declared the member per-object — tclsh:
        //   set p [::C new]; oo::objdefine $p { method ghost {} {} }
        //   set o $p; oo::objdefine $o { deletemethod ghost }   ;# succeeds
        // The keys are different bindings to the analyser, so the only sound
        // reading is "declared per-object somewhere in this document ⇒ the
        // retraction may be legal".
        // `o`'s own construction *is* in view, so the completeness gate
        // passes and only the declared-anywhere reading keeps this silent.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C {}\n\
             set p [::C new]\n\
             oo::objdefine $p { method ghost {} { return g } }\n\
             set o [::C new]\n\
             set o $p\n\
             oo::objdefine $o { deletemethod ghost }",
            "tcl9.0",
        );
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
    }

    #[test]
    fn per_object_w315_abstains_when_any_receiver_is_unresolved() {
        // TN (CRITICAL FP guard). An `oo::objdefine` whose receiver resolves
        // to nothing statically may define members on *any* object —
        // including the one another site retracts from — so the whole
        // document abstains.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C {}\n\
             set o [::C new]\n\
             oo::objdefine [pick] { method ghost {} { return g } }\n\
             oo::objdefine $o { deletemethod ghost }",
            "tcl9.0",
        );
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
    }

    #[test]
    fn w315_stays_silent_for_every_legal_order() {
        // TN ×7, all oracle-pinned as succeeding on tclsh 9.0.4 and 8.6.14.
        // Note especially the last two: rename onto a name *deleted earlier in
        // the same body* is legal, so the check has to read the side's table
        // state at the point the word runs, not the body's final contents.
        for body in [
            // declare-then-retract, both sides
            "method a {} {}\nmethod b {} {}\ndeletemethod a",
            "self { method a {} {}\nmethod b {} {}\ndeletemethod a }",
            // rename onto a fresh name
            "method a {} {}\nrenamemethod a fresh",
            // rename onto a name that exists only on the *other* side — legal:
            // `oo::class create ::R7 { method a {} {} ; self { method b {} {} }
            //  ; renamemethod a b }` -> info class methods ::R7 -> b
            "method a {} {}\nself { method b {} {} }\nrenamemethod a b",
            // delete then redeclare the same name
            "method a {} {}\ndeletemethod a\nmethod a {} {}",
            // rename onto a name deleted earlier in the same body
            "method a {} {}\nmethod b {} {}\ndeletemethod b\nrenamemethod a b",
            // chained renames
            "method a {} {}\nrenamemethod a b\nrenamemethod b c",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(&format!("oo::class create ::C {{ {body} }}"), "tcl9.0");
            assert!(!has_w315(&r), "body: {body} -> {:?}", w315_messages(&r));
        }
    }

    #[test]
    fn a_cross_side_visibility_word_is_not_a_w315() {
        // TN (CRITICAL). `export`/`unexport` are the words whose cross-side form
        // is a **silent no-op**, not the hard error `deletemethod` raises — the
        // distinction the oracle pins. Byte-identical on 9.0.4 and 8.6.14:
        //   oo::class create N1 { method onlyinst {} {} }
        //   oo::define N1 { self unexport onlyinst }  ;# succeeds, no effect
        //   oo::class create N2 { self { method onlyclass {} {} } }
        //   oo::define N2 { unexport onlyclass }      ;# succeeds, no effect
        //   oo::define N3 { export ghost }            ;# succeeds even for a
        //   oo::define N4 { self export ghost }       ;# name nothing declares
        for body in [
            "method onlyinst {} {}\nself unexport onlyinst",
            "self { method onlyclass {} {} }\nunexport onlyclass",
            "export ghost",
            "self export ghost",
            "filter ghost",
            "self filter ghost",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(&format!("oo::class create ::C {{ {body} }}"), "tcl9.0");
            assert!(!has_w315(&r), "body: {body} -> {:?}", w315_messages(&r));
        }
    }

    #[test]
    fn w315_abstains_on_a_dynamic_source_name() {
        // TN. A `$var` / `[cmd]` *source* name resolves to nothing statically:
        // it may or may not name a live member, so neither the removal, the
        // tombstone, nor the abort has evidence behind it — abstain on all
        // three rather than guess.
        for body in [
            "method m {} {}\ndeletemethod $gone",
            "method m {} {}\nrenamemethod $old new",
            "method m {} {}\ndeletemethod [pick]",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(&format!("oo::class create ::C {{ {body} }}"), "tcl9.0");
            assert!(!has_w315(&r), "body: {body} -> {:?}", w315_messages(&r));
            assert!(
                r.all_classes["::C"].methods.contains_key("m"),
                "body: {body}: a dynamic retraction must not remove a member",
            );
            assert!(
                r.all_classes["::C"].retracted_members.is_empty(),
                "body: {body}: {:?}",
                r.all_classes["::C"].retracted_members,
            );
        }
    }

    #[test]
    fn a_dynamic_rename_destination_still_retracts_the_source() {
        // TN for the *destination* half, which is not symmetric with the source.
        // Whatever `$n` turns out to be, `renamemethod m $n` definitely takes
        // `m` away — `::C m` is an unknown method afterwards on 9.0.4 and
        // 8.6.14 alike — so retracting the source is the faithful answer even
        // though the arrival name is unknowable. Only the arrival abstains, and
        // with no static destination there is nothing to check for a collision.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method m {} { return m }\n\
             method n {} { return n }\n\
             renamemethod m $n }",
            "tcl9.0",
        );
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(!c.methods.contains_key("m"), "{:?}", c.methods);
        assert!(
            c.methods.contains_key("n"),
            "the collision guess is not made"
        );
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
    }

    #[test]
    fn a_cross_file_stub_retraction_is_a_tombstone_not_a_w315() {
        // TN (CRITICAL FP guard). This is the *normal* cross-file shape: the
        // class is created in another file, so this record has no member tables
        // to judge against and an absent name is expected, not an error. The
        // retraction travels as a tombstone and nothing is reported.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::define ::C { deletemethod m }\n\
             oo::define ::D { self deletemethod cm }\n\
             oo::define ::E { renamemethod old new }",
            "tcl9.0",
        );
        assert!(!has_w315(&r), "{:?}", w315_messages(&r));
        assert_eq!(
            r.all_classes["::C"].retracted_members,
            vec![MemberRetractionRecord::deletion(
                "m".to_string(),
                MemberSide::Instance
            )],
        );
        assert!(r.all_classes["::C"].via_define);
    }

    #[test]
    fn a_same_file_define_extending_a_local_class_is_not_a_stub() {
        // TP boundary of the `via_define` gate. An `oo::define` on a class this
        // same file created reuses that class's record, member tables included,
        // so its table state is complete and an absent name really is the hard
        // error — oracle: `oo::class create ::C { method kept {} {} }` then
        // `oo::define ::C { deletemethod ghost }` fails `method ghost does not
        // exist` on 9.0.4 and 8.6.14.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method kept {} { return k } }\n\
             oo::define ::C { deletemethod ghost }",
            "tcl9.0",
        );
        assert_eq!(
            w315_messages(&r),
            vec!["this class definition cannot run: method \"ghost\" does not exist".to_string()],
        );
        assert!(!r.all_classes["::C"].via_define);
        // No tombstone: the two readings are mutually exclusive and the class
        // handler kept the one its knowledge supports.
        assert!(
            r.all_classes["::C"].retracted_members.is_empty(),
            "{:?}",
            r.all_classes["::C"].retracted_members,
        );
    }

    #[test]
    fn a_move_records_the_member_state_it_ran_against() {
        // The moved member's declaration site is the
        // `renamemethod`'s destination word, so a *rename* of it rewrites that
        // word — and the gate that decides whether the result still runs needs
        // the table as it stood at the move. Captured with the source already
        // removed and the destination not yet inserted, which is exactly what
        // the interpreter reads at that point.
        let src = "oo::class create ::C { method old {} { return 1 }\n\
                   method sib {} { return 2 }\n\
                   renamemethod old new }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert_eq!(c.renamed_members.len(), 1, "{:?}", c.renamed_members);
        let moved = &c.renamed_members[0];
        assert_eq!(moved.source, "old");
        assert_eq!(moved.destination, "new");
        assert_eq!(moved.side, MemberSide::Instance);
        assert_eq!(
            &src[moved.destination_span.start() as usize..moved.destination_span.end() as usize],
            "new",
        );
        // `sib` is live at the move; `old` is not (it was just retracted) and
        // `new` is not (it has not arrived yet).
        assert_eq!(moved.blocked, vec!["sib".to_string()]);
    }

    #[test]
    fn the_move_record_answers_which_new_names_would_abort() {
        // The shared fold both consumers use: the walker asks it about the
        // destination actually written (that is how W315 is decided) and the
        // rename gate asks it about the name the user typed. Oracle, identical
        // on tclsh 9.0.4 and 8.6.14 — no class is created in either case:
        //   { method old {} {…} ; renamemethod old old }
        //        -> cannot rename method to itself
        //   { method old {} {…} ; method sib {} {…} ; renamemethod old sib }
        //        -> method called sib already exists
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method old {} { return 1 }\n\
             method sib {} { return 2 }\n\
             renamemethod old new }",
            "tcl9.0",
        );
        let moved = &r.all_classes["::C"].renamed_members[0];
        assert_eq!(
            moved.abort_if_renamed_to("old"),
            Some(DefinitionAbortKind::RenameToItself),
        );
        assert_eq!(
            moved.abort_if_renamed_to("sib"),
            Some(DefinitionAbortKind::DestinationExists),
        );
        // TN: a fresh name is fine, and so is the destination it already has.
        assert_eq!(moved.abort_if_renamed_to("fresh"), None);
        // The mirror direction, from the same record.
        assert!(moved.collides_with_renaming("sib", "new"));
        assert!(!moved.collides_with_renaming("sib", "other"));
    }

    #[test]
    fn a_cross_side_name_is_not_in_the_move_snapshot() {
        // TN (CRITICAL). Collisions are side-local: `method old {} {…}` +
        // `self { method sib {} {…} }` + `renamemethod old sib` runs fine and
        // leaves `info class methods ::C1` -> sib (9.0.4 / 8.6.14). So a
        // class-side `sib` must not appear in an instance-side move's snapshot.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method old {} { return 1 }\n\
             self { method sib {} { return 2 } }\n\
             renamemethod old new }",
            "tcl9.0",
        );
        let moved = &r.all_classes["::C"].renamed_members[0];
        assert!(moved.blocked.is_empty(), "{:?}", moved.blocked);
        assert_eq!(moved.abort_if_renamed_to("sib"), None);
    }

    #[test]
    fn the_move_snapshot_honours_body_order_in_both_directions() {
        // TN ×2, both oracle-pinned legal on 9.0.4 and 8.6.14:
        //   { method old {} {} ; method sib {} {} ; deletemethod sib
        //     renamemethod old sib }                 -> info class methods -> sib
        //   { method old {} {} ; renamemethod old sib ; method sib {} {} }
        //                                            -> info class methods -> sib
        // so a name deleted *before* the move is free, and one declared
        // *after* it never collides with it.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method old {} { return 1 }\n\
             method sib {} { return 2 }\n\
             deletemethod sib\n\
             renamemethod old new }",
            "tcl9.0",
        );
        assert_eq!(
            r.all_classes["::C"].renamed_members[0].abort_if_renamed_to("sib"),
            None,
            "a name deleted before the move is free",
        );
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::D { method old {} { return 1 }\n\
             renamemethod old new\n\
             method sib {} { return 2 } }",
            "tcl9.0",
        );
        assert_eq!(
            r.all_classes["::D"].renamed_members[0].abort_if_renamed_to("sib"),
            None,
            "a name declared after the move never collides with it",
        );
    }

    #[test]
    fn a_rejected_rename_records_no_move() {
        // A move real Tcl refuses never happened, so there is nothing for the
        // rename gate to reason about — only the W315 it already drew.
        for body in [
            "method a {} {}\nrenamemethod a a",
            "method a {} {}\nmethod b {} {}\nrenamemethod a b",
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(&format!("oo::class create ::C {{ {body} }}"), "tcl9.0");
            assert!(
                r.all_classes["::C"].renamed_members.is_empty(),
                "body: {body}: {:?}",
                r.all_classes["::C"].renamed_members,
            );
            assert!(has_w315(&r), "body: {body}");
        }
    }

    #[test]
    fn a_blocked_rename_keeps_both_members_navigable() {
        // Navigation-resilience pin for the aborting shapes. Real Tcl creates no
        // class at all, so there is no "right" answer to mirror — the useful one
        // keeps every declaration the author wrote reachable rather than letting
        // the wreckage take one with it.
        let src = "oo::class create ::C { method a {} { return a }\n\
                   method b {} { return b }\n\
                   renamemethod a b }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.methods.contains_key("a"), "source kept: {:?}", c.methods);
        let b = c.methods.get("b").expect("destination kept");
        assert!(
            src[b.body_span.start() as usize..b.body_span.end() as usize].contains("return b"),
            "the destination keeps its OWN body",
        );
    }

    #[test]
    fn w315_is_reported_once_per_offending_word() {
        // A class extended by several `oo::define` blocks drains its aborts
        // after each block, so an earlier block's report is never re-emitted
        // when a later one runs.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::class create ::C { method kept {} { return k } }\n\
             oo::define ::C { deletemethod ghost }\n\
             oo::define ::C { method extra {} { return e } }\n\
             oo::define ::C { deletemethod other }",
            "tcl9.0",
        );
        assert_eq!(
            w315_messages(&r),
            vec![
                "this class definition cannot run: method \"ghost\" does not exist".to_string(),
                "this class definition cannot run: method \"other\" does not exist".to_string(),
            ],
        );
    }

    #[test]
    fn w315_points_at_the_offending_word() {
        // The span is the argument word, not the whole statement — a squiggle
        // under `ghost` / the destination name, which is what the reader needs.
        let src = "oo::class create ::C { deletemethod ghost }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == tcl_core_types::DiagCode::W315)
            .expect("W315");
        assert_eq!(
            &src[d.span.start() as usize..d.span.end() as usize],
            "ghost"
        );
    }

    #[test]
    fn a_stub_retraction_of_an_undeclared_member_leaves_a_tombstone() {
        // TP for the cross-document channel. This document
        // is the `oo::define ::C { deletemethod m }` half of a two-file program:
        // it has no local `m` to remove, so the removal has to travel as a
        // tombstone or the workspace keeps advertising a method that sourcing
        // this file deletes. The side travels with it — a `self`-scoped
        // retraction tombstones the class-object side.
        let mut a = Analyser::new();
        let r = a.analyse(
            "oo::define ::C { deletemethod m }\n\
             oo::define ::D { self deletemethod cm }",
            "tcl9.0",
        );
        assert_eq!(
            r.all_classes["::C"].retracted_members,
            vec![MemberRetractionRecord::deletion(
                "m".to_string(),
                MemberSide::Instance
            )],
        );
        assert_eq!(
            r.all_classes["::D"].retracted_members,
            vec![MemberRetractionRecord::deletion(
                "cm".to_string(),
                MemberSide::ClassObject
            )],
        );
    }

    #[test]
    fn a_stub_renamemethod_tombstones_only_the_source_name() {
        // TN for the tombstone's shape: `renamemethod old new` removes `old` and
        // *creates* `new` (oracle: `info class methods ::I3` -> new, and
        // `[::I3 new] new` answers), so tombstoning `new` would suppress a live
        // member another document legitimately declares. Which arguments a
        // retracting word removes is registry data
        // ([`tcl_registry::definer::MemberRetraction::FirstArgument`]), not a
        // keyword match here.
        let mut a = Analyser::new();
        let r = a.analyse("oo::define ::C { renamemethod old new }", "tcl9.0");
        assert_eq!(
            r.all_classes["::C"]
                .retracted_members
                .iter()
                .map(|r| (r.member.clone(), r.side))
                .collect::<Vec<_>>(),
            vec![("old".to_string(), MemberSide::Instance)],
        );
        // …and the arrival travels with it: the stub has no
        // `MethodDef` to move, so the destination name is what lets the
        // workspace join re-key the defining file's record.
        assert_eq!(
            r.all_classes["::C"].retracted_members[0].arrival.as_deref(),
            Some("new"),
        );
    }

    #[test]
    fn visibility_sets_keep_only_the_last_writer() {
        // `exports` / `unexports` each record the
        // *last* explicit writer for a name, and the cross-file consumer
        // (`workspace_index::method_dispatch_chain`) reads any `exports` entry
        // as decisive — so a name must never sit in both. Oracle, identical on
        // tclsh 9.0.4 and 8.6.14:
        //   oo::class create L1 { method m {} {…}; export m; unexport m }
        //   info class methods ::L1  ->            ;  [L1 new] m -> unknown method
        //   oo::class create L2 { method m {} {…}; unexport m; export m }
        //   info class methods ::L2  -> m          ;  [L2 new] m -> 1
        // Every spelling that writes the sets is covered: unwrapped (which had
        // the same double-entry bug before this change) and `private`-scoped.
        for (body, last, want_vis) in [
            ("export m\nunexport m", "unexports", "unexported"),
            ("unexport m\nexport m", "exports", "public"),
            (
                "private export m\nprivate unexport m",
                "unexports",
                "unexported",
            ),
            ("private unexport m\nprivate export m", "exports", "public"),
            (
                "private { export m }\nprivate { unexport m }",
                "unexports",
                "unexported",
            ),
        ] {
            let src = format!("oo::class create ::C {{ method m {{}} {{ return 1 }}\n{body} }}");
            let mut a = Analyser::new();
            let r = a.analyse(&src, "tcl9.0");
            let c = r.all_classes.get("::C").expect("::C recorded");
            let (winner, loser) = if last == "exports" {
                (&c.exports, &c.unexports)
            } else {
                (&c.unexports, &c.exports)
            };
            assert!(winner.contains("m"), "{body}: {last} must hold `m`");
            assert!(
                !loser.contains("m"),
                "{body}: the superseded set still holds `m` — cross-file dispatch \
                 reads any `exports` entry as decisive",
            );
            assert_eq!(c.methods["m"].visibility, want_vis, "{body}");
        }
    }

    #[test]
    fn a_self_scoped_visibility_word_never_touches_the_instance_sets() {
        // TN for the same sets: they are the *instance*-side record, so a
        // class-object-side flip must stay out of them entirely (in either
        // direction) — otherwise it would re-state an unrelated instance
        // method's export bit cross-file.
        let src = "oo::class create ::C {\n\
                   method m {} { return 1 }\n\
                   self { method m {} { return 2 }\n\
                   unexport m\n\
                   export m\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.exports.is_empty(), "{:?}", c.exports);
        assert!(c.unexports.is_empty(), "{:?}", c.unexports);
        assert_eq!(c.methods["m"].visibility, "public");
        assert_eq!(c.class_methods["m"].visibility, "public");
    }

    #[test]
    fn unwrapped_deletemethod_does_not_touch_the_class_side() {
        // TN. The unwrapped word is instance-scoped; a class-object-side member
        // of the same name survives it. (Real Tcl goes further and makes the
        // cross-side form a hard definition-aborting error — `oo::define ::I5
        // { deletemethod cm }` over a `self`-only `cm` raises `method cm does
        // not exist` and leaves `info object methods ::I5` -> cm — so a
        // document that reaches this shape never ran; keeping the class-side
        // entry is the abstaining answer either way.)
        let src = "oo::class create ::C {\n\
                   self { method cm {} { return c } }\n\
                   }\n\
                   oo::define ::C { deletemethod cm }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let c = r.all_classes.get("::C").expect("::C recorded");
        assert!(c.class_methods.contains_key("cm"));
    }

    #[test]
    fn unwrapped_non_destructive_members_do_not_retract() {
        // TN for the registry flag: `export` / `unexport` / `filter` name a
        // method without removing it, so the unwrapped arm must leave them be.
        for member in ["export", "unexport", "filter"] {
            let src =
                format!("oo::class create ::C {{ method m {{}} {{ return 1 }}\n{member} m }}");
            let mut a = Analyser::new();
            let r = a.analyse(&src, "tcl9.0");
            assert!(
                r.all_classes["::C"].methods.contains_key("m"),
                "`{member}` must not retract",
            );
        }
    }

    #[test]
    fn an_unwrapped_retracted_member_can_be_redeclared_by_a_later_body() {
        // Source-order guard, unwrapped half. Retraction happens where the body
        // is walked, so a later `oo::define` redeclaration wins rather than the
        // name being erased document-wide.
        let src = "oo::class create ::C { method m {} { return 1 } }\n\
                   oo::define ::C { deletemethod m }\n\
                   oo::define ::C { method m {} { return 2 } }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(r.all_classes["::C"].methods.contains_key("m"));
    }

    #[test]
    fn objdefine_deletemethod_drops_the_per_object_member() {
        // The per-object table is the same instance-side routing. Oracle:
        //   oo::objdefine $o { method im {} {…}; deletemethod im }
        //   info object methods $o  ->            (empty)
        // `oo::objdefine` records into a throwaway `ClassDef` that never
        // reaches `all_classes`, so this asserts the walk simply does not
        // panic or resurrect the name anywhere.
        let src = "oo::class create ::C { method m {} { return m } }\n\
                   set o [::C new]\n\
                   oo::objdefine $o { method im {} { return i }\n\
                   deletemethod im }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(!r.all_classes.contains_key("::@objdefine@::o"));
        assert!(r.all_classes["::C"].methods.contains_key("m"));
    }

    // snit (tcllib) type / widget support.  Verified against real
    // `tclsh8.6` + tcllib.

    #[test]
    fn snit_type_recorded_as_class_with_members() {
        let src = "snit::type ::foo::Bar {\n\
                   variable v1\n\
                   typevariable tv1\n\
                   method m1 {a b} { return [expr {$a+$b+$v1}] }\n\
                   typemethod tm1 {} { return $tv1 }\n\
                   constructor {args} { set v1 0 }\n\
                   destructor { unset v1 }\n\
                   typeconstructor { set tv1 0 }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let c = r.all_classes.get("::foo::Bar").expect("Bar class recorded");
        assert_eq!(c.metaclass, "snit::type");
        assert!(c.methods.contains_key("m1"));
        assert!(c.class_methods.contains_key("tm1"));
        assert!(c.class_methods.contains_key("<typeconstructor>"));
        assert_eq!(c.constructors.len(), 1);
        assert!(c.destructor.is_some());
        assert_eq!(c.variables, vec!["v1".to_string(), "tv1".to_string()]);
    }

    #[test]
    fn snit_widget_keeps_win_and_hull_vars() {
        // A snit::widget injects `win` and `hull` instance variables — both
        // are recorded (only the four implicit scalars are filtered).
        let src = "snit::widget Dial {\n\
                   variable state\n\
                   method draw {} { return $win }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let c = r.all_classes.get("::Dial").expect("Dial recorded");
        assert_eq!(c.metaclass, "snit::widget");
        assert_eq!(
            c.variables,
            vec!["win".to_string(), "hull".to_string(), "state".to_string()]
        );
    }

    #[test]
    fn snit_method_body_suppresses_self_dispatch_and_implicit_vars() {
        // Inside a snit method, `$self`/`$component` dispatch and reads of
        // instance variables must not false-fire W307 (non-literal command),
        // W210 (read-before-set), or W211/W214 (unused).
        let src = "snit::widget mywidget {\n\
                   variable helper\n\
                   component inner\n\
                   method draw {} {\n\
                       $self configure -bg white\n\
                       $inner render\n\
                       $helper compute\n\
                       return $win\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        for code in ["W210", "W211", "W214", "W307", "W308"] {
            assert!(
                !r.diagnostics.iter().any(|d| d.code.as_str() == code),
                "{code} must not fire in a snit method body: {:?}",
                r.diagnostics
            );
        }
    }

    #[test]
    fn snit_widgetadaptor_and_qualified_definer() {
        let mut a = Analyser::new();
        let r = a.analyse("::snit::widgetadaptor Foo { method m {} {} }", "tcl8.6");
        let c = r.all_classes.get("::Foo").expect("Foo recorded");
        assert_eq!(c.metaclass, "::snit::widgetadaptor");
        assert!(c.methods.contains_key("m"));
    }

    #[test]
    fn non_snit_command_is_not_a_class() {
        // A plain command that merely starts with `snit` is not a definer.
        let mut a = Analyser::new();
        let r = a.analyse("snitch foo { bar }", "tcl8.6");
        assert!(r.all_classes.is_empty());
    }

    // [incr Tcl] `itcl::class` — recorded as a `ClassDef` with method scopes,
    // access modifiers unwrapped, `inherit` → superclasses, `this` implicit.

    #[test]
    fn itcl_class_recorded_with_members() {
        let src = "itcl::class ::widgets::Dial {\n\
                   inherit Base\n\
                   variable value 0\n\
                   common count 0\n\
                   constructor {args} { set value 0 }\n\
                   destructor { unset value }\n\
                   method spin {delta} { incr value $delta }\n\
                   proc reset {} { set count 0 }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let c = r
            .all_classes
            .get("::widgets::Dial")
            .expect("Dial class recorded");
        assert_eq!(c.metaclass, "itcl::class");
        assert_eq!(c.superclasses, vec!["Base".to_string()]);
        assert!(c.methods.contains_key("spin"));
        assert!(
            c.class_methods.contains_key("reset"),
            "proc is a class method"
        );
        assert_eq!(c.constructors.len(), 1);
        assert!(c.destructor.is_some());
        // `variable` + `common` declarations are recorded (implicit `this` is
        // filtered).
        assert_eq!(c.variables, vec!["value".to_string(), "count".to_string()]);
    }

    #[test]
    fn itcl_access_modifiers_unwrap_with_visibility() {
        let src = "itcl::class C {\n\
                   public method api {} {}\n\
                   private method helper {} {}\n\
                   protected variable state 0\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let c = r.all_classes.get("::C").expect("C recorded");
        assert_eq!(c.methods["api"].visibility, "public");
        assert_eq!(c.methods["helper"].visibility, "private");
        // The wrapped `protected variable state` is still a declared variable.
        assert!(c.variables.contains(&"state".to_string()));
    }

    #[test]
    fn itcl_method_body_suppresses_this_and_instance_vars() {
        // Inside an itcl method, `$this` dispatch and reads of instance /
        // `common` variables must not false-fire W210/W211/W307.
        let src = "itcl::class C {\n\
                   variable handler\n\
                   common registry\n\
                   method run {} {\n\
                       $this configure\n\
                       $handler process\n\
                       return $registry\n\
                   }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        for code in ["W210", "W211", "W214", "W307", "W308"] {
            assert!(
                !r.diagnostics.iter().any(|d| d.code.as_str() == code),
                "{code} must not fire in an itcl method body: {:?}",
                r.diagnostics
            );
        }
    }

    #[test]
    fn non_itcl_command_is_not_a_class() {
        // A command that merely starts with `itcl` is not a definer.
        let mut a = Analyser::new();
        let r = a.analyse("itclish foo { bar }", "tcl8.6");
        assert!(r.all_classes.is_empty());
    }

    // OO body-walks: `initialise` body, `property -get/-set` accessor bodies,
    // and the `new` / `createWithNamespace` class-command variants.

    #[test]
    fn oo_initialise_body_is_walked() {
        // A `variable` read inside `initialise { … }` must not false-fire
        // W210 read-before-set — the class-level init body is walked with the
        // class's instance variables visible.
        let src = "oo::class create Foo {\n\
                   variable cache\n\
                   initialise { set cache [dict create] }\n\
                   method get {k} { return [dict get $cache $k] }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        assert!(
            !r.diagnostics
                .iter()
                .any(|d| matches!(d.code.as_str(), "W210" | "W211")),
            "initialise body should be walked cleanly: {:?}",
            r.diagnostics
        );
    }

    /// A class-shared variable set up by the class-level `initialize` script
    /// and reached from a method through `classvariable` must not draw a
    /// read-before-set.
    ///
    /// Oracled on tclsh 9.0.4: this exact class answers `5e-6`. The
    /// `initialize` body runs in the class's own object namespace, so the
    /// write and the read live in different frames — which is precisely why
    /// `classvariable` has to be modelled as a declaration rather than as a
    /// plain local.
    #[test]
    fn classvariable_reaches_a_variable_initialise_declared() {
        let src = "oo::class create Foo {\n\
                   initialize {\n\
                   variable Pitch\n\
                   const Pitch 5e-6\n\
                   }\n\
                   method m {} { classvariable Pitch; return $Pitch }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(
            !r.diagnostics.iter().any(|d| d.code.as_str() == "W210"),
            "classvariable reaches the initialise-declared cell: {:?}",
            r.diagnostics
        );
    }

    /// Near variants of the same shape, each **run** on tclsh
    /// 9.0.4: a plain `set` instead of `const`, a value-bearing
    /// `variable`, the British `initialise` spelling, the `oo::define`
    /// form, two names in one `classvariable` call (both must bind — a
    /// `VarWrite` role on index 0 alone leaves the second unbound), and a
    /// write/read split across two methods.
    ///
    /// The `variable Pitch` before the `const` is load-bearing,
    /// not noise: an `initialize` script runs in a call frame, so a bare
    /// `const Pitch 5e-6` there makes a *frame-local* constant that no
    /// method can reach (tclsh 9.0.4: `can't read "Pitch": no such
    /// variable`). Only the `variable` declaration aims the write at the
    /// class-shared cell — which is why that shape is absent from this
    /// clean-list.
    #[test]
    fn classvariable_variants_stay_clean() {
        for (label, src) in [
            (
                "set instead of const",
                "oo::class create Foo {\n\
                 initialize { variable Pitch; set Pitch 5e-6 }\n\
                 method m {} { classvariable Pitch; return $Pitch }\n\
                 }",
            ),
            (
                "value-bearing variable",
                "oo::class create Foo {\n\
                 initialize { variable Pitch 5e-6 }\n\
                 method m {} { classvariable Pitch; return $Pitch }\n\
                 }",
            ),
            (
                "initialise spelling",
                "oo::class create Foo {\n\
                 initialise { variable Pitch; const Pitch 5e-6 }\n\
                 method m {} { classvariable Pitch; return $Pitch }\n\
                 }",
            ),
            (
                "oo::define form",
                "oo::class create Foo {}\n\
                 oo::define Foo {\n\
                 initialize { variable Pitch; const Pitch 5e-6 }\n\
                 method m {} { classvariable Pitch; return $Pitch }\n\
                 }",
            ),
            (
                "two names in one call",
                "oo::class create Foo {\n\
                 initialize { variable a 1; variable b 2 }\n\
                 method m {} { classvariable a b; return [list $a $b] }\n\
                 }",
            ),
            (
                "written in one method, read in another",
                "oo::class create Foo {\n\
                 method w {} { classvariable Count; set Count 1 }\n\
                 method r {} { classvariable Count; return $Count }\n\
                 }",
            ),
            (
                // The `classvariable(n)` manual page's own example.
                "manual-page Counted example",
                "oo::class create Counted {\n\
                 initialise { variable count 0 }\n\
                 variable number\n\
                 constructor {} { classvariable count; set number [incr count] }\n\
                 method report {} { classvariable count; puts \"$number of $count\" }\n\
                 }",
            ),
        ] {
            let mut a = Analyser::new();
            let r = a.analyse(src, "tcl9.0");
            assert!(
                !r.diagnostics
                    .iter()
                    .any(|d| matches!(d.code.as_str(), "W210" | "W211")),
                "{label}: {:?}",
                r.diagnostics
            );
        }
    }

    /// The other half: the classvariable handling must not silence a genuine
    /// unbound read. Without `classvariable`, a method's `$Pitch` is an
    /// *instance* variable that the class-level `initialize` never wrote —
    /// tclsh 9.0.4 raises `can't read "Pitch": no such variable` — so W210
    /// is correct and has to stay.
    #[test]
    fn a_method_read_without_classvariable_still_warns() {
        let src = "oo::class create Foo {\n\
                   initialize { variable Pitch; const Pitch 5e-6 }\n\
                   method m {} { ::return $Pitch }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(
            r.diagnostics.iter().any(|d| d.code.as_str() == "W210"),
            "an instance-side read of a class-scoped cell is a real bug: {:?}",
            r.diagnostics
        );
    }

    /// The same snippet under 8.6 reports what 8.6 actually lacks —
    /// `initialize` and `const` are both 9.0 members — and never W210.
    /// `classvariable` itself is reachable there only through Tcllib's
    /// `ooutil`, which the document requires.
    #[test]
    fn the_reporter_snippet_under_86_reports_the_missing_commands() {
        let src = "package require ooutil\n\
                   oo::class create Foo {\n\
                   initialize { variable Pitch; const Pitch 5e-6 }\n\
                   method m {} { classvariable Pitch; return $Pitch }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(
            !codes.contains(&"W210"),
            "8.6 must not add a read-before-set: {:?}",
            r.diagnostics
        );
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code.as_str() == "W002" && d.message.contains("'const'")),
            "8.6 has no `const` (TIP 677 is 9.0): {:?}",
            r.diagnostics
        );
    }

    /// `classvariable` binds only literal, unqualified names: a
    /// substitution names no cell the analyser can see, so it stays the
    /// W212 it already was rather than silently declaring `$dyn`.
    #[test]
    fn a_dynamic_classvariable_name_is_not_a_declaration() {
        let src = "oo::class create Foo { method m {} { classvariable $dyn; return $Pitch } }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(
            r.diagnostics.iter().any(|d| d.code.as_str() == "W212"),
            "a substituted name is still reported: {:?}",
            r.diagnostics
        );
    }

    #[test]
    fn oo_property_accessor_bodies_are_walked() {
        // `-get`/`-set` accessor bodies are walked with the instance variable
        // `val` and the implicit `value` visible — no false W210 / W307.
        // `property` is a 9.0 member, so the vector runs under a 9.0 dialect.
        let src = "oo::configurable create Bar {\n\
                   variable val\n\
                   property color -get { return $val } -set { set val $value }\n\
                   }";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(r.all_classes.contains_key("::Bar"));
        assert!(
            !r.diagnostics
                .iter()
                .any(|d| matches!(d.code.as_str(), "W210" | "W307")),
            "property accessor bodies should be walked cleanly: {:?}",
            r.diagnostics
        );
    }

    #[test]
    fn oo_class_create_with_namespace_is_not_exported() {
        // C Tcl 9.0.4 and 8.6 both reject this ordinary command dispatch:
        // createWithNamespace exists internally but is not exported on
        // oo::class. A rejected call cannot introduce a class.
        let mut a = Analyser::new();
        let r = a.analyse("oo::class createWithNamespace MyCls ::ns { }", "tcl8.6");
        assert!(
            !r.all_classes.keys().any(|k| k.contains("MyCls")),
            "an unexported manufacturer must not record a class: {:?}",
            r.all_classes.keys().collect::<Vec<_>>()
        );
    }
}
