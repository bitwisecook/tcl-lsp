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

//! Top-level walker for the `signature_scan` module.
//!
//! Walks segmented commands and dispatches them to per-command
//! handlers in [`super::handlers`]. Definer commands — the class
//! systems and `proc` — are dispatched from registry data
//! ([`dispatch_definer`]: `definition_body` grammar family + traits),
//! never a hardcoded name list. Body recursion into braced
//! scripts (proc bodies, namespace-eval bodies, structured-command
//! branches) lives here too — it must not depend on the IR
//! lowering pass, which is the whole reason the `signature_scan`
//! module exists.
//!
//! Public-to-the-module entry points:
//!
//! - [`scan`] — the main walker; called by
//!   [`super::extract_signatures`] for the top-level source and
//!   recursively by [`maybe_recurse_body`] for braced bodies.
//! - [`maybe_recurse_body`] — gates body recursion on `Str`
//!   (braced) tokens; called from the registry-dispatched namespace-eval arm,
//!   `handle_clause_bodies` (`if`, `try`: the clause plan's script words) and
//!   `handle_catch` here.
//! - [`scan_factory_candidates`] — secondary walker called from
//!   `handle_proc`; only collects four-token factory candidates and
//!   recurses into structural-control bodies via
//!   `scan_factory_structural`.

use std::collections::HashSet;

use tcl_lexer::{Token, TokenType};
use tcl_registry::ClausePlan;
use tcl_registry::Traits;
use tcl_registry::arg_role::ArgRole;
use tcl_registry::definer::{DefinitionDispatcher, DefinitionShape};
use tcl_registry::hooks::{AnalyserHookId, LoweringHookId};

use super::ctx::ScanCtx;
use super::handlers;
use super::types::SignatureCommandInvocation;
use tcl_registry::NativeProcedureDefinitionGrammar as _;
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::segment_commands_with_offset_and_config;
use tcl_source::segment::segment_commands_with_recovery_and_config;

/// Walk *source* as a Tcl script, emitting records for every command
/// the dispatcher recognises.
///
/// When `body_token` is `Some`, the spans on every record are
/// relocated into the outer source buffer's offset space (the body
/// token's content position is used as the base offset). Body
/// recursion never runs segmenter-level error recovery — recovery
/// only fires at the top-level entry point, where the segmented
/// stream feeds workspace-index consumers that must not be silently
/// truncated by a single unclosed delimiter.
pub(super) fn scan_in_context(
    source: &str,
    body_token: Option<Token>,
    namespace: &tcl_names::namespace::SignatureNamespaceScope,
    conditional: bool,
    known_commands: &HashSet<&str>,
    ctx: &mut ScanCtx,
) {
    let label = namespace.display().unwrap_or_default();
    let previous = ctx.namespace_scope.replace(namespace.clone());
    scan(source, body_token, &label, conditional, known_commands, ctx);
    ctx.namespace_scope = previous;
}

pub(super) fn scan(
    source: &str,
    body_token: Option<Token>,
    ns_prefix: &str,
    conditional: bool,
    known_commands: &HashSet<&str>,
    ctx: &mut ScanCtx,
) {
    let owns_image = body_token.is_none() && ctx.original_image.is_none();
    if owns_image {
        ctx.original_image = Some(tcl_lexer::SourceImage::document(source));
    }
    let commands = match body_token {
        None => segment_commands_with_recovery_and_config(source, known_commands, ctx.config),
        Some(tok) => {
            let base = tok.span.start() + u32::from(tok.content_offset);
            segment_commands_with_offset_and_config(source, base, ctx.config.nested())
        }
    };
    for cmd in commands {
        if cmd.is_partial || cmd.argv.is_empty() {
            continue;
        }
        let head = cmd.name();
        if head.is_empty() {
            continue;
        }
        let original_words = ctx.original_command_words(&cmd).unwrap_or_default();
        let previous_words = std::mem::replace(&mut ctx.original_words, original_words);
        record_written_command_invocation(&cmd, head, ctx);
        // Record command-prefix callback heads (`lsort -command cb`, `trace
        // add … cb`, …) as their own invocations so background-scanned files
        // feed find-references / call-hierarchy / usage counts / callback
        // arity through the same substrate as ordinary calls.
        record_command_prefix_invocations(&cmd, ctx);
        let dispatch = resolve_scan_dispatch(&cmd, ctx);
        let mut selected_texts = cmd.texts.clone();
        if let Some(dispatch) = &dispatch {
            dispatch
                .canonical_command
                .clone_into(&mut selected_texts[0]);
        }
        let texts = &selected_texts;
        let argv = &cmd.argv;
        let handled = dispatch.as_ref().is_some_and(|dispatch| {
            record_selected_alias(&cmd, dispatch, ns_prefix, ctx) || {
                if dispatch.analyser == Some(AnalyserHookId::NamespaceEval)
                    && cmd.single_token_word.get(2) != Some(&true)
                {
                    return true;
                }
                if dispatch.analyser == Some(AnalyserHookId::Source)
                    && cmd
                        .expand_word
                        .as_ref()
                        .is_some_and(|words| words.iter().any(|&word| word))
                {
                    return true;
                }
                dispatch_signature_handler(
                    dispatch,
                    texts,
                    argv,
                    ns_prefix,
                    conditional,
                    known_commands,
                    ctx,
                )
            }
        });
        let definer = !handled
            && dispatch.as_ref().is_some_and(|dispatch| {
                dispatch_definer(
                    dispatch,
                    texts,
                    argv,
                    &cmd.single_token_word,
                    ns_prefix,
                    ctx,
                )
            });
        if !handled && !definer {
            record_unhandled_command(head, texts, argv, ns_prefix, ctx);
        }
        ctx.original_words = previous_words;
    }
    if owns_image {
        ctx.original_image = None;
    }
}

fn record_unhandled_command(
    head: &str,
    texts: &[String],
    argv: &[Token],
    ns_prefix: &str,
    ctx: &mut ScanCtx<'_>,
) {
    if let Some(namespace) = ctx
        .current_namespace(ns_prefix)
        .and_then(|scope| scope.source_spelling(ctx.name_policy()))
    {
        handlers::maybe_handle_import_wrapper(head, texts, argv, &namespace, &mut ctx.result);
    }
    handlers::maybe_record_factory_candidate(head, texts, argv, ns_prefix, ctx);
}

fn record_written_command_invocation(cmd: &SegmentedCommand, head: &str, ctx: &mut ScanCtx<'_>) {
    let arg_count = if cmd
        .expand_word
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .skip(1)
        .copied()
        .any(|expanded| expanded)
    {
        None
    } else {
        Some(cmd.argv.len().saturating_sub(1))
    };
    ctx.result
        .command_invocations
        .push(SignatureCommandInvocation {
            original_name_input: ctx
                .original_name_key(cmd.argv[0].span)
                .map(super::scope::SignatureSourceNameInput::OriginalWord),
            ..SignatureCommandInvocation::written(head.to_owned(), cmd.argv[0].span, arg_count)
        });
}

fn record_selected_alias(
    cmd: &SegmentedCommand,
    dispatch: &ResolvedScanDispatch,
    namespace: &str,
    ctx: &mut ScanCtx<'_>,
) -> bool {
    use tcl_registry::{AliasTargetLookup, CommandBindingTransition};
    let Some(CommandBindingTransition::Alias {
        source_interpreter,
        alias,
        target_interpreter,
        target,
        arguments,
        target_lookup,
    }) = dispatch.transitions.command_bindings().next()
    else {
        return false;
    };
    if !tcl_model::alias::is_current_interpreter(source_interpreter)
        || !tcl_model::alias::is_current_interpreter(target_interpreter)
    {
        return true;
    }
    let alias_span = alias
        .argument_index()
        .and_then(|ordinal| cmd.argv.get(ordinal + 1))
        .map(|token| token.span);
    let (Some(alias), Some(target), Some(scope)) = (
        alias.literal(),
        target.literal(),
        ctx.current_namespace(namespace),
    ) else {
        return true;
    };
    let Some((qualified_name, source_name)) = ctx.publication_name(
        &scope,
        alias,
        tcl_syntax::naming::NativeNamePurpose::AliasPublication,
        match alias_span {
            Some(span) => span,
            None => return true,
        },
    ) else {
        return true;
    };
    let extras: Option<Vec<_>> = arguments
        .iter()
        .map(|argument| argument.literal().map(str::to_owned))
        .collect();
    let Some(extras) = extras else {
        return true;
    };
    let target = match target_lookup {
        AliasTargetLookup::Global => {
            super::types::SignatureCommandAliasTarget::WrittenGlobal(target.to_owned())
        }
        AliasTargetLookup::CallerNamespace => {
            super::types::SignatureCommandAliasTarget::WrittenCaller(target.to_owned())
        }
    };
    ctx.result.command_aliases.insert(
        qualified_name.clone(),
        super::types::SignatureCommandAlias {
            source_name,
            qualified_name,
            target,
            extras,
        },
    );
    true
}

/// Readonly source descriptors selected together with this command's original
/// operands. None of these possible hooks establishes an entered handler.
#[derive(Clone)]
struct ResolvedScanDispatch {
    canonical_command: &'static str,
    analyser: Option<AnalyserHookId>,
    lowering: Option<LoweringHookId>,
    clause_plan: Option<ClausePlan>,
    auto_path: Option<(usize, Vec<usize>)>,
    option_end: usize,
    definition_body: Option<&'static tcl_registry::definer::DefinitionBodyGrammar>,
    traits: Traits,
    manufacturer: Option<tcl_registry::definer::ManufacturerMethod>,
    procedure_words: Option<tcl_registry::ProcedureWords>,
    transitions: tcl_registry::StateTransitions,
    source_path: Option<(usize, bool)>,
}

/// Every body position comes from the selected shared clause walk. Its argument
/// indices already include a selected member; the direct argv gate makes the
/// corresponding original written word exactly one index greater.
fn clause_body_words(plan: &ClausePlan) -> impl Iterator<Item = usize> + '_ {
    plan.clauses
        .iter()
        .enumerate()
        .filter(|&(index, _)| !plan.falls_through(index))
        .filter_map(|(_, clause)| clause.operand(ArgRole::Body))
        .map(|word| word + 1)
}

fn resolve_scan_dispatch(
    command: &SegmentedCommand,
    ctx: &ScanCtx<'_>,
) -> Option<ResolvedScanDispatch> {
    ctx.with_selected_schema(command, |schema| {
        let descriptors = schema.authored_source_descriptors();
        let spec = descriptors.command;
        let manufacturer = schema
            .words
            .arguments()
            .literal_at(0)
            .and_then(|word| {
                if spec.manufacturer_methods.is_empty() {
                    spec.definition_body?.manufacturer(word)
                } else {
                    spec.manufacturer_methods
                        .iter()
                        .find(|method| method.keyword == word)
                }
            })
            .filter(|method| method.visibility == tcl_registry::definer::MemberVisibility::Exported)
            .copied();
        let procedure_words = schema
            .semantics
            .procedure_definition
            .and_then(|descriptor| {
                use tcl_registry::native_procedure::NativeProcedureDefinitionSelection;
                match descriptor.select(schema.words.arguments()) {
                    NativeProcedureDefinitionSelection::Valid(words) => {
                        Some(tcl_registry::ProcedureWords {
                            name: words.name_at,
                            params: words.parameters_at,
                            statics: words.statics_at,
                            body: words.body_at,
                        })
                    }
                    NativeProcedureDefinitionSelection::Invalid => None,
                    // Authored source-only shape is its own selected purpose. It
                    // does not acquire a native parameter parser or definition.
                    NativeProcedureDefinitionSelection::Unknown => schema
                        .authored_source_procedure_arguments()
                        .map(|words| tcl_registry::ProcedureWords {
                            name: words.name,
                            params: words.parameters,
                            statics: None,
                            body: words.body,
                        }),
                }
            });
        let (roles, complete) = schema.authored_source_argument_roles();
        let mut targets = roles.iter().filter_map(|&(ordinal, role)| {
            (role == ArgRole::VarWrite)
                .then_some(schema.semantics.argument_offset + usize::from(ordinal) + 1)
        });
        let target = targets.next().filter(|_| targets.next().is_none());
        let count = schema.words.arguments().exact_argv_len();
        let auto_path = complete.then_some(()).and_then(|()| {
            let target = target?;
            let count = count?;
            let values = match schema.semantics.var_elements_effect {
                Some(tcl_registry::VarElementsEffect::AppendsListElements { values_from }) => {
                    (schema.semantics.argument_offset + usize::from(values_from) + 1..=count)
                        .collect()
                }
                _ if schema.semantics.value.writes_value_word() && count > 1 => vec![count],
                _ => return None,
            };
            Some((target, values))
        });
        ResolvedScanDispatch {
            canonical_command: schema.canonical_command,
            analyser: schema.semantics.analyser_hook,
            lowering: schema.semantics.lowering_hook,
            clause_plan: schema.clause_plan(),
            auto_path,
            option_end: schema.option_effects().option_end + 1,
            definition_body: schema.authored_source_definition_body_grammar(),
            traits: schema.semantics.traits,
            manufacturer,
            procedure_words,
            transitions: schema.state_transitions(),
            source_path: match tcl_registry::source_file::path_candidate(schema.words.arguments()) {
                tcl_native_model::source_file::SourceFileSelection::Selected(path) => Some((
                    path.path_at + 1,
                    schema.words.arguments().literal_at(path.path_at).is_some(),
                )),
                _ => None,
            },
        }
    })
}

fn dispatch_signature_handler(
    dispatch: &ResolvedScanDispatch,
    texts: &[String],
    argv: &[Token],
    ns_prefix: &str,
    conditional: bool,
    known_commands: &HashSet<&str>,
    ctx: &mut ScanCtx<'_>,
) -> bool {
    let checked_namespace = ctx
        .current_namespace(ns_prefix)
        .and_then(|scope| scope.source_spelling(ctx.name_policy()));
    if matches!(
        dispatch.analyser,
        Some(
            AnalyserHookId::NamespaceImport
                | AnalyserHookId::NamespaceForget
                | AnalyserHookId::Source
        )
    ) && checked_namespace.is_none()
    {
        return true;
    }
    let compatibility_namespace = checked_namespace.as_deref().unwrap_or(ns_prefix);
    match dispatch.analyser {
        Some(AnalyserHookId::NamespaceEval) => {
            handlers::handle_namespace_eval(
                texts,
                argv,
                ns_prefix,
                conditional,
                known_commands,
                ctx,
            );
        }
        Some(AnalyserHookId::NamespaceImport) => handlers::handle_namespace_import_in_context(
            texts,
            argv,
            compatibility_namespace,
            ctx.name_policy(),
            ctx.namespace_scope.as_ref(),
            dispatch.option_end,
            &mut ctx.result,
        ),
        Some(AnalyserHookId::NamespaceForget) => handlers::handle_namespace_forget_in_context(
            texts,
            argv,
            compatibility_namespace,
            ctx.name_policy(),
            ctx.namespace_scope.as_ref(),
            dispatch.option_end,
            &mut ctx.result,
        ),
        Some(AnalyserHookId::PackageRequire) => {
            record_package_require(texts, argv, conditional, dispatch.option_end, ctx);
        }
        Some(AnalyserHookId::PackageProvide) if texts.len() >= 3 => {
            record_package_provide(texts, argv, conditional, ctx);
        }
        Some(AnalyserHookId::PackageIfneeded) if texts.len() >= 5 => {
            record_package_ifneeded(texts, argv, ctx);
        }
        Some(AnalyserHookId::Source) => {
            if let Some((path, is_literal)) = dispatch.source_path
                && let (Some(text), Some(token)) = (texts.get(path), argv.get(path))
            {
                ctx.result
                    .source_targets
                    .push(super::types::SignatureSource {
                        original_project_source_load: None,
                        original_interpreter_source_load: None,
                        raw_path: text.clone(),
                        range: token.span,
                        is_literal,
                        site_namespace: tcl_syntax::naming::qualify_namespace(
                            compatibility_namespace,
                            "",
                        ),
                    });
            }
        }
        // Alias publication is handled only by the same selected transition.
        // Queries and invalid/computed layouts cannot borrow positional names.
        Some(AnalyserHookId::InterpAlias) => {}
        Some(AnalyserHookId::Rename) => {
            record_command_rename(texts, argv, ns_prefix, ctx);
        }
        Some(AnalyserHookId::Catch) => {
            handle_catch(texts, argv, ns_prefix, known_commands, ctx);
        }
        // `if` and `try` carry no analyser hook — their
        // clause-carrying bodies walk through the lowering hook they still
        // have instead.
        _ if matches!(
            dispatch.lowering,
            Some(LoweringHookId::If | LoweringHookId::Try)
        ) =>
        {
            handle_clause_bodies(dispatch, texts, argv, ns_prefix, known_commands, ctx);
        }
        // Search-path records use the selected receiver and value operands,
        // including their member offset. This is possible source metadata,
        // not a completed assignment or actual list contents.
        _ if dispatch.auto_path.is_some() => {
            let (target, values) = dispatch.auto_path.as_ref().expect("selected operands");
            handlers::handle_auto_path_at(texts, argv, *target, values, &mut ctx.result);
        }
        _ => return false,
    }
    true
}

fn record_command_rename(texts: &[String], argv: &[Token], ns_prefix: &str, ctx: &mut ScanCtx<'_>) {
    if let (Some(old), Some(new), Some(scope)) = (
        texts.get(1),
        texts.get(2).filter(|new| !new.is_empty()),
        ctx.current_namespace(ns_prefix),
    ) && let Some((qualified_name, source_name)) = ctx.publication_name(
        &scope,
        new,
        tcl_syntax::naming::NativeNamePurpose::RenameDestination,
        argv[2].span,
    ) {
        ctx.result.renames.insert(
            qualified_name.clone(),
            super::types::SignatureRename {
                source_name,
                qualified_name,
                target: old.clone(),
            },
        );
    }
}

fn record_package_require(
    texts: &[String],
    argv: &[Token],
    conditional: bool,
    option_end: usize,
    ctx: &mut ScanCtx<'_>,
) {
    let before = ctx.result.package_requires.len();
    handlers::handle_selected_package_require(
        texts,
        argv,
        conditional,
        option_end,
        &mut ctx.result,
    );
    if let Some(record) = ctx.result.package_requires.get(before) {
        let original = ctx
            .original_name_key(record.range)
            .map(super::scope::SignatureSourceNameInput::OriginalWord)
            .map(super::original_name::SourcePackageName::from_input);
        let name_ordinal = argv.iter().position(|token| token.span == record.range);
        let requirements = name_ordinal.map_or_else(Vec::new, |name| {
            argv[name + 1..]
                .iter()
                .map(|token| {
                    ctx.original_name_key(token.span)
                        .map(super::scope::SignatureSourceNameInput::OriginalWord)
                })
                .collect()
        });
        ctx.result.package_requires[before].original_name = original;
        ctx.result.package_requires[before].original_requirements = requirements;
    }
}

fn record_package_provide(
    texts: &[String],
    argv: &[Token],
    conditional: bool,
    ctx: &mut ScanCtx<'_>,
) {
    let original_name = ctx
        .original_name_key(argv[2].span)
        .map(super::scope::SignatureSourceNameInput::OriginalWord)
        .map(super::original_name::SourcePackageName::from_input);
    ctx.result
        .package_provides
        .push(crate::declarations::PackageProvide {
            original_name,
            name: texts[2].clone(),
            version: texts.get(3).cloned(),
            range: argv[0].span,
            conditional,
        });
}

fn record_package_ifneeded(texts: &[String], argv: &[Token], ctx: &mut ScanCtx<'_>) {
    let original_name = ctx
        .original_name_key(argv[2].span)
        .map(super::scope::SignatureSourceNameInput::OriginalWord)
        .map(super::original_name::SourcePackageName::from_input);
    ctx.result
        .package_ifneededs
        .push(crate::declarations::PackageIfneeded {
            original_name,
            name: texts[2].clone(),
            version: texts[3].clone(),
            range: argv[0].span,
        });
}

/// Dispatch the selected source descriptor's definition grammar. Renamed
/// implementations share the same layout; replaced or unavailable heads have
/// no descriptor here. This describes declarations, not successful creation.
fn dispatch_definer(
    dispatch: &ResolvedScanDispatch,
    texts: &[String],
    argv: &[Token],
    single_token_word: &[bool],
    ns_prefix: &str,
    ctx: &mut ScanCtx,
) -> bool {
    if let Some(grammar) = dispatch.definition_body {
        let mut definitions = super::types::SignatureScanResult::default();
        let handled = match grammar.profile.definition_shape {
            DefinitionShape::MetaclassScript
                if dispatch.traits.contains(Traits::IS_OO_METACLASS) =>
            {
                if let Some(method) = &dispatch.manufacturer {
                    handlers::handle_oo_class(texts, argv, method, ns_prefix, &mut definitions);
                }
                true
            }
            DefinitionShape::NamedScript => {
                match grammar.command_installation().map(|row| row.dispatcher) {
                    Some(DefinitionDispatcher::SnitType) => {
                        handlers::handle_snit_type(texts, argv, ns_prefix, &mut definitions);
                        true
                    }
                    Some(DefinitionDispatcher::ItclClass) => {
                        handlers::handle_itcl_class(texts, argv, ns_prefix, &mut definitions);
                        true
                    }
                    None => false,
                }
            }
            DefinitionShape::VariableDictionary => {
                handlers::handle_jim_class(texts, argv, ns_prefix, &mut definitions);
                true
            }
            DefinitionShape::MetaclassScript
            | DefinitionShape::ConditionalScript
            | DefinitionShape::Declaration => false,
        };
        if let Some(scope) = ctx.current_namespace(ns_prefix) {
            for mut declaration in definitions.classes.into_values() {
                let Some(index) = argv
                    .iter()
                    .position(|token| token.span == declaration.name_range)
                else {
                    continue;
                };
                if single_token_word.get(index) != Some(&true)
                    || !matches!(argv[index].kind, TokenType::Str | TokenType::Esc)
                {
                    continue;
                }
                let Some((qualified, source_name)) = ctx.publication_name(
                    &scope,
                    &texts[index],
                    if grammar.profile.has_native_definition_workers() {
                        tcl_syntax::naming::NativeNamePurpose::OoObjectPublication
                    } else {
                        tcl_syntax::naming::NativeNamePurpose::CommandPublication
                    },
                    argv[index].span,
                ) else {
                    continue;
                };
                declaration.qualified_name = qualified;
                declaration.source_name = source_name;
                declaration.name = declaration
                    .source_name
                    .as_ref()
                    .and_then(|name| name.slot().simple.try_utf8().ok())
                    .map_or_else(|| declaration.name.clone(), str::to_owned);
                ctx.result.class_declarations.push(declaration.clone());
                let ambiguous = ctx.result.class_declarations.iter().any(|other| {
                    other.qualified_name == declaration.qualified_name
                        && other.source_name != declaration.source_name
                });
                if ambiguous {
                    ctx.result.classes.remove(&declaration.qualified_name);
                } else {
                    ctx.result
                        .classes
                        .insert(declaration.qualified_name.clone(), declaration);
                }
            }
        }
        return handled;
    }
    // `tcl::OptProc name optlist body`: a real proc
    // definer, but `optlist` is never the arity-relevant param list the
    // way `proc`'s own second argument is — the runtime always installs
    // a plain `args` catch-all — so it needs its own handler rather than
    // `handle_proc`'s literal `parse_param_list(&texts[2])`, which would
    // record `optlist`'s own descriptor words as the recorded arity and
    // misreport a cross-file caller's true argument count.
    if dispatch.analyser == Some(tcl_registry::hooks::AnalyserHookId::OptProc) {
        handlers::handle_opt_proc(texts, argv, ns_prefix, ctx);
        return true;
    }
    if dispatch.traits.contains(Traits::DEFINES_PROCEDURE) {
        if let Some(words) = dispatch.procedure_words {
            handlers::handle_proc_with_words(texts, argv, single_token_word, words, ns_prefix, ctx);
        }
        return true;
    }
    false
}

/// Record `cmd`'s [`tcl_registry::arg_role::ArgRole::CommandPrefix`] callback
/// heads (`lsort -command cb`, `trace add … cb`) as command invocations, so a
/// background-scanned file's callbacks feed find-references / call-hierarchy /
/// usage counts / callback-arity through the same substrate as ordinary calls.
///
/// No-op when the context carries no registry (focused unit tests) or the call
/// has no arguments.
fn record_command_prefix_invocations(cmd: &SegmentedCommand, ctx: &mut ScanCtx<'_>) {
    // naming.callback.lookup-scope-owner
    // docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md
    for written in 1..cmd.argv.len() {
        let Some(original) = ctx.original_callback_prefix(cmd, written) else {
            continue;
        };
        let Some(appended) = original.appended_arity() else {
            continue;
        };
        let Some((name, range)) = original.reported_source_head() else {
            continue;
        };
        let name = name.to_owned();
        let lookup = original.lookup().cloned();
        let name_input = original.name_input().clone();
        let baked = original.baked_argument_count();
        ctx.result
            .command_invocations
            .push(SignatureCommandInvocation {
                original_callback_signature_lookup: None,
                original_callback_prefix: Some(std::sync::Arc::new(original)),
                original_lookup: lookup,
                original_name_input: Some(name_input),
                lookup: crate::signature_scan::types::SignatureCommandLookup::DeferredReference,
                name,
                range,
                resolved_qualified_name: None,
                resolved_user_definition: false,
                resolved_definition: None,
                resolved_command_reference: None,
                resolution_candidates: Vec::new(),
                argc: None,
                callback_arity: Some(appended),
                callback_baked_args: baked,
                indirect: false,
                rename_safe: false,
                existence_probe: false,
                is_mathfunc_call: false,
                ensemble_dispatch: None,
            });
    }
}

/// Recurse into a braced body script.
///
/// Only `Str` (braced) bodies
/// can be statically analysed; substituted bodies (`$body`,
/// `[gen_body]`) cannot be re-segmented and are skipped.
pub(super) fn maybe_recurse_body(
    body_text: &str,
    body_tok: Token,
    ns_prefix: &str,
    conditional: bool,
    known_commands: &HashSet<&str>,
    ctx: &mut ScanCtx,
) {
    if body_tok.kind != TokenType::Str {
        return;
    }
    scan(
        body_text,
        Some(body_tok),
        ns_prefix,
        conditional,
        known_commands,
        ctx,
    );
}

// Body-recursion handlers
// Handlers for commands that recurse into braced bodies.

/// Recurse into every script word of a clause-carrying call (`if`'s bodies,
/// `try`'s protected body, handlers and `finally`), read from the call's
/// clause plan. Every recursed body is marked `conditional=true`: it is
/// branch-selected or guarded, so nothing it records dominates the code after
/// the command.
fn handle_clause_bodies(
    dispatch: &ResolvedScanDispatch,
    texts: &[String],
    argv: &[Token],
    ns_prefix: &str,
    known_commands: &HashSet<&str>,
    ctx: &mut ScanCtx,
) {
    let Some(plan) = dispatch.clause_plan.as_ref() else {
        return;
    };
    for word in clause_body_words(plan) {
        if let (Some(text), Some(tok)) = (texts.get(word), argv.get(word)) {
            maybe_recurse_body(text, *tok, ns_prefix, true, known_commands, ctx);
        }
    }
}

fn handle_catch(
    texts: &[String],
    argv: &[Token],
    ns_prefix: &str,
    known_commands: &HashSet<&str>,
    ctx: &mut ScanCtx,
) {
    // `catch SCRIPT ?RESULTVAR? ?OPTIONSVAR?` — only the first argument
    // is a body. Marked `conditional=true` since the body is guarded
    // (it could throw before reaching subsequent statements).
    if texts.len() < 2 {
        return;
    }
    maybe_recurse_body(&texts[1], argv[1], ns_prefix, true, known_commands, ctx);
}

/// Scan a proc body specifically for factory-wrapper candidate
/// calls.
///
/// Unlike [`scan`], this walker
/// only collects four-token `HEAD NAME ARGS BODY` shaped calls and
/// recurses into structural-control bodies (`if` / `catch` / `try`
/// / namespace-evaluation) that commonly wrap factory calls. It
/// deliberately does **not** emit nested proc / namespace-import
/// records — those would be incorrect because nested `proc`
/// statements inside a proc body only take effect when that proc
/// is invoked.
pub(super) fn scan_factory_candidates_in_context(
    body_text: &str,
    body_tok: Token,
    namespace: &tcl_names::namespace::SignatureNamespaceScope,
    ctx: &mut ScanCtx,
) {
    let label = namespace.display().unwrap_or_default();
    let previous = ctx.namespace_scope.replace(namespace.clone());
    scan_factory_candidates(body_text, body_tok, &label, ctx);
    ctx.namespace_scope = previous;
}

pub(super) fn scan_factory_candidates(
    body_text: &str,
    body_tok: Token,
    ns_prefix: &str,
    ctx: &mut ScanCtx,
) {
    let base = body_tok.span.start() + u32::from(body_tok.content_offset);
    let commands = segment_commands_with_offset_and_config(body_text, base, ctx.config.nested());
    for cmd in commands {
        if cmd.is_partial || cmd.argv.is_empty() {
            continue;
        }
        let head = cmd.name();
        if head.is_empty() {
            continue;
        }
        let original_words = ctx.original_command_words(&cmd).unwrap_or_default();
        let previous_words = std::mem::replace(&mut ctx.original_words, original_words);
        let texts = &cmd.texts;
        let argv = &cmd.argv;
        let structural = resolve_scan_dispatch(&cmd, ctx)
            .as_ref()
            .is_some_and(|dispatch| {
                if dispatch.analyser == Some(AnalyserHookId::NamespaceEval)
                    && cmd.single_token_word.get(2) != Some(&true)
                {
                    return true;
                }
                scan_factory_structural(dispatch, texts, argv, ns_prefix, ctx)
            });
        if !structural {
            handlers::maybe_record_factory_candidate(head, texts, argv, ns_prefix, ctx);
        }
        ctx.original_words = previous_words;
    }
}

/// Recurse into a structural command's braced bodies for factory
/// candidates only.
///
/// Same set of structural
/// commands and same body offsets as the main typed structural handlers
/// walkers, but the recursive call is `scan_factory_candidates`
/// (not `scan`) so only factory-shaped calls are collected.
fn scan_factory_structural(
    dispatch: &ResolvedScanDispatch,
    texts: &[String],
    argv: &[Token],
    ns_prefix: &str,
    ctx: &mut ScanCtx,
) -> bool {
    if dispatch.analyser == Some(AnalyserHookId::NamespaceEval) && texts.len() >= 4 {
        let raw_ns = &texts[2];
        let Some(scope) = ctx.namespace_context(ns_prefix, raw_ns, argv[2].span) else {
            return true;
        };
        if argv[3].kind == TokenType::Str {
            scan_factory_candidates_in_context(&texts[3], argv[3], &scope, ctx);
        }
        return true;
    }
    if matches!(
        dispatch.lowering,
        Some(LoweringHookId::If | LoweringHookId::Try)
    ) {
        // The clause plan's script words — `if`'s bodies, `try`'s protected
        // body, handlers and `finally` — never a keyword walk.
        if let Some(plan) = dispatch.clause_plan.as_ref() {
            for word in clause_body_words(plan) {
                if let (Some(text), Some(tok)) = (texts.get(word), argv.get(word))
                    && tok.kind == TokenType::Str
                {
                    scan_factory_candidates(text, *tok, ns_prefix, ctx);
                }
            }
        }
        return true;
    }
    if dispatch.analyser == Some(AnalyserHookId::Catch) {
        if texts.len() >= 2 && argv[1].kind == TokenType::Str {
            scan_factory_candidates(&texts[1], argv[1], ns_prefix, ctx);
        }
        return true;
    }
    false
}
