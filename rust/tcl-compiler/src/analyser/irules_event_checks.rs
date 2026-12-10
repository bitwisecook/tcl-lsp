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

//! Analyser-level iRules event-context checks.
//!
//! These checks run per command from
//! [`super::commands::Analyser::emit_dispatch_site_diagnostics`] and
//! are all gated on the `f5-irules` dialect.  Several of them also
//! consult the enclosing `when EVENT` block via
//! [`super::state::Analyser::current_event`] — set during the body
//! walk of a `when` command.
//!
//! Diagnostic codes:
//!
//! - **IRULE1002** (WARNING): unknown iRules event name.
//! - **IRULE1003** (WARNING): deprecated iRules event.
//! - **IRULE1004** (HINT): event-handler priority omitted where that
//!   handler's registry policy requires an explicit value.
//! - **IRULE2003** (ERROR): unsafe iRules command (context escalation).
//! - **IRULE3102** (WARNING): `HTTP::path`/`uri`/`query` getter without `-normalized`.
//! - **IRULE4001** (WARNING): write to `static::` outside `RULE_INIT`.
//! - **IRULE4003** (HINT): variable scoping concern across events.
//! - **IRULE5001** (HINT): ungated `log` in a high-frequency event.
//! - **IRULE5003** (HINT): `while {$v != 0}` decrement loop can miss zero.
//! - **IRULE5006** (WARNING): top-level-only command in a nested body.
//! - **IRULE5007** (WARNING): event-context command used at top level.
//! - **IRULE6001** (WARNING): global namespace variable usage.

use std::{collections::HashSet, sync::OnceLock};
use tcl_core_types::DiagCode;

use tcl_lexer::{SourceMap, Token, TokenType};
use tcl_registry::events::{EventProps, EventRegistry, EventRequires};
use tcl_registry::f5::{
    DnsNameGetterValidity, IruleModule, RuleInitLoadOutcome, RuleInitRuntimeOutcome, RuntimeFact,
    dns_name_getter, evidence::gtm_scope_build,
};
use tcl_registry::profiles::ProfileRegistry;
use tcl_registry::{ArgRole, CommandRegistry, Traits, hooks::LoweringHookId};

use crate::segmenter::SegmentedCommand;

use super::state::Analyser;
use super::types::{CodeFix, Diagnostic, Severity};

/// Process-wide cached iRules event registry.  The data is static, so
/// building it once and sharing it avoids rebuilding the table on every
/// command (`EventRegistry::build` walks the whole event-props table).
pub(super) fn event_registry() -> &'static EventRegistry {
    static REGISTRY: OnceLock<EventRegistry> = OnceLock::new();
    REGISTRY.get_or_init(EventRegistry::build)
}

/// Return argument values only when each word is a syntactically literal
/// single token. The registry evidence matcher owns the measured forms.
fn literal_irules_args<'a>(
    args: &'a [String],
    arg_tokens: &[Token],
    arg_single: &[bool],
) -> Option<(Vec<&'a str>, Vec<usize>)> {
    if args.len() != arg_tokens.len() || args.len() != arg_single.len() {
        return None;
    }
    let mut literal_args = Vec::with_capacity(args.len());
    let mut braced_args = Vec::new();
    for (index, ((arg, token), single)) in args.iter().zip(arg_tokens).zip(arg_single).enumerate() {
        if !single || !matches!(token.kind, TokenType::Esc | TokenType::Str) {
            return None;
        }
        if token.kind == TokenType::Str {
            braced_args.push(index);
        }
        literal_args.push(arg.as_str());
    }
    Some((literal_args, braced_args))
}

/// Process-wide cached F5 profile registry.  Like [`event_registry`], the
/// data is static, so building it once and sharing it avoids rebuilding the
/// profile / protocol-namespace tables on every IRULE1001 check.
fn profile_registry() -> &'static ProfileRegistry {
    static REGISTRY: OnceLock<ProfileRegistry> = OnceLock::new();
    REGISTRY.get_or_init(ProfileRegistry::build)
}

/// `profile_info_description` — an informational hint string when a command's
/// `required` profiles are not confirmed present on the file, or `None` when
/// there is no requirement or the file's profile stack already covers it.
fn profile_info_description(
    required: &[&str],
    file_profiles: &[&str],
    profiles: &ProfileRegistry,
) -> Option<String> {
    if required.is_empty() || profiles.stack_satisfies(required, file_profiles) {
        return None;
    }
    let mut sorted: Vec<&str> = required.to_vec();
    sorted.sort_unstable();
    Some(format!(
        "assumes profile {} on the virtual server",
        sorted.join(" or ")
    ))
}

/// A `; `-joined human-readable list of the protocol-stack requirements
/// an `event` fails to satisfy for a command.
fn missing_requirements_description(
    props: &EventProps,
    requires: &EventRequires,
    profiles: &ProfileRegistry,
) -> String {
    let mut reasons: Vec<String> = Vec::new();
    if requires.flow && !props.flow {
        reasons.push("no active traffic flow (non-flow event)".to_string());
    }
    if requires.client_side && !props.client_side {
        reasons.push("no client-side connection".to_string());
    }
    if requires.server_side && !props.server_side {
        reasons.push("no server-side connection".to_string());
    }
    if let Some(t) = requires.transport
        && !props.transport.contains(&t)
    {
        let actual = if props.transport.is_empty() {
            "none".to_string()
        } else {
            props.transport.join("/")
        };
        reasons.push(format!("transport is {actual}, needs {t}"));
    }
    if !requires.profiles.is_empty()
        && !profiles.stack_satisfies(requires.profiles, props.implied_profiles)
    {
        let mut sorted: Vec<&str> = requires.profiles.to_vec();
        sorted.sort_unstable();
        reasons.push(format!("requires profile {}", sorted.join(" or ")));
    }
    reasons.join("; ")
}

pub(in crate::analyser) fn is_hot_event(event: &str) -> bool {
    event_registry().get_props(event).is_some_and(|p| p.hot)
}

/// Whether `event` is deprecated at `target` — the unified lifecycle rule:
/// deprecation applies only while the event is still available, so a retired
/// event reports as retired (IRULE1002), never as deprecated.
fn is_deprecated_event(event: &str, target: Option<&str>) -> bool {
    event_registry()
        .get_props(event)
        .is_some_and(|p| p.is_deprecated(target))
}

/// Every argument index this call writes as a variable, as the registry
/// resolves it for *these* arguments — `arg_role_resolver` first, then the
/// static `arg_roles` table and any repeated tail
/// ([`tcl_registry::CommandRegistry::arg_indices_for_role`]).
///
/// Registry-driven rather than a per-command table of single indices: it
/// covers every multi-name writer (`catch {…} ::err`, `lassign $l ::a ::b`,
/// `regexp … ::m`, `scan … ::v`) and does not read `array names ::x` — whose
/// subcommand declares [`ArgRole::VarRead`] — as a write.
fn var_write_indices(registry: &CommandRegistry, cmd_name: &str, args: &[String]) -> Vec<usize> {
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    registry.arg_indices_for_role(cmd_name, &arg_strs, ArgRole::VarWrite)
}

/// Return the `static::` variable name a command
/// writes, or `None`.
fn static_var_from_set<'a>(cmd_name: &str, args: &'a [String]) -> Option<&'a str> {
    if cmd_name == "set" && args.first().is_some_and(|f| f.starts_with("static::")) {
        return Some(args[0].as_str());
    }
    if cmd_name == "array" && args.len() >= 2 && args[0] == "set" && args[1].starts_with("static::")
    {
        return Some(args[1].as_str());
    }
    None
}

/// Whether this call destroys the variables it names rather than assigning
/// them — [`Traits::DESTROYS_VARIABLE`] on the command (`unset`), or the
/// resolved subcommand's `destructive` flag (`array unset`, `dict unset`).
/// A destroyer never *creates* the implicit global that IRULE6001's `RULE_INIT`
/// variant reports.
fn destroys_variables(registry: &CommandRegistry, cmd_name: &str, args: &[String]) -> bool {
    let Some(spec) = registry.get(cmd_name) else {
        return false;
    };
    spec.traits.contains(Traits::DESTROYS_VARIABLE)
        || args
            .first()
            .and_then(|sub| spec.resolve_subcommand(sub))
            .is_some_and(|sub| sub.destructive)
}

pub(super) fn literal_command_head(command: &SegmentedCommand) -> Option<&str> {
    (!command.is_partial
        && command.word_views_aligned()
        && command.expand_word.is_none()
        && command.single_token_word.first() == Some(&true)
        && matches!(command.argv.first()?.kind, TokenType::Esc | TokenType::Str)
        && !command.name().contains('\\'))
    .then(|| command.name())
}

fn literal_local_target(command: &SegmentedCommand) -> Option<&str> {
    let [name, _] = command.args() else {
        return None;
    };
    let [target, _] = command.arg_tokens() else {
        return None;
    };
    (command.arg_single_token().first() == Some(&true)
        && matches!(target.kind, TokenType::Esc | TokenType::Str)
        && tcl_syntax::naming::is_bare_var_name(name)
        && !name.contains(':'))
    .then_some(name)
}

fn scalar_message_word<'src>(
    command: &SegmentedCommand,
    source: &SourceMap<'src>,
) -> Option<&'src str> {
    let mut message = command
        .word_fragments
        .get(2)?
        .iter()
        .filter(|fragment| !fragment.text.is_empty());
    match (message.next(), message.next()) {
        (Some(fragment), None) if fragment.token.kind == TokenType::Var => {
            Some(source.token_text(fragment.token))
        }
        _ => None,
    }
}

fn only_local_logs_and_copies(
    commands: &[SegmentedCommand],
    source: &SourceMap<'_>,
    registry: &CommandRegistry,
    initial: &str,
) -> bool {
    let mut aliases = HashSet::from([initial]);
    let mut logged = false;
    for command in commands {
        let Some(head) = literal_command_head(command) else {
            return false;
        };
        let [first, _] = command.arg_tokens() else {
            return false;
        };
        if !scalar_message_word(command, source).is_some_and(|name| aliases.contains(name)) {
            return false;
        }
        if registry.get(head).and_then(|spec| spec.lowering_hook) == Some(LoweringHookId::Set) {
            if !literal_local_target(command).is_some_and(|target| aliases.insert(target)) {
                return false;
            }
        } else if command.arg_single_token().first() == Some(&true)
            && crate::irules_checks::local_log_message(registry, head, command.args(), first.kind)
        {
            logged = true;
        } else {
            return false;
        }
    }
    logged
}

impl Analyser {
    /// Run every analyser-level iRules event check for one command.
    /// No-op outside the `f5-irules` dialect.  Called from
    /// `emit_dispatch_site_diagnostics`.
    pub(super) fn emit_irules_event_checks(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
        scope_path: &[usize],
    ) {
        if !self.profile.is_irules() {
            return;
        }
        let event = self.current_event.clone();
        let event_ref = event.as_deref();
        if let Some(ev) = event_ref {
            self.emit_irule1001_command_event_validity(
                cmd_name, args, arg_tokens, arg_single, cmd_tok, ev,
            );
        }
        self.emit_irule1002_unknown_event(cmd_name, args, arg_tokens, arg_single);
        self.emit_irule1003_deprecated_event(cmd_name, args, arg_tokens, arg_single);
        self.emit_irule1004_event_handler_missing_priority(
            cmd_name, args, arg_tokens, arg_single, cmd_tok,
        );
        self.emit_irule2003_unsafe_command(cmd_name, cmd_tok);
        self.emit_irule3102_unnormalised_getter(cmd_name, args, cmd_tok);
        self.suppress_irule3102_for_direct_log_message(
            cmd_name, args, arg_tokens, arg_single, cmd_tok,
        );
        self.emit_irule5001_ungated_log(cmd_name, cmd_tok, event_ref);
        self.emit_irule4001_static_write(cmd_name, args, cmd_tok, event_ref);
        self.emit_irule4003_var_scope(cmd_name, args, cmd_tok, event_ref);
        self.emit_irule6001_global_var(cmd_name, args, arg_tokens, cmd_tok, event_ref);
        let execution_context = self.irules_execution_context(scope_path);
        self.emit_irule5006_top_level_only(cmd_name, cmd_tok, execution_context);
        self.emit_irule5007_top_level_executable(cmd_name, cmd_tok, execution_context);
        self.emit_irule5003_loop_bound_inequality(cmd_name, args, arg_tokens);
    }

    /// Compute and cache the file-level profile stack for IRULE1001's
    /// informational hint.  No-op outside
    /// the `f5-irules` dialect.  Called once from [`Self::analyse`] after the
    /// registry is built; the result is read immutably by
    /// [`Self::emit_irule1001_command_event_validity`].
    pub(super) fn compute_irules_file_profiles(&mut self) {
        if !self.profile.is_irules() {
            return;
        }
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        self.irules_file_profiles = Some(
            tcl_registry::profiles::compute_file_profiles_with_registry_and_head_resolver(
                &self.source,
                event_registry(),
                profile_registry(),
                registry,
                &self.head_identities,
            ),
        );
    }

    /// **IRULE1001.** A command used in an iRules event where it is invalid or
    /// ineffective — registry-legality-matrix driven:
    ///
    /// - **Warning** when the command is illegal in the event: either
    ///   explicitly excluded (`'X' cannot be used in EVENT. Available in: …`)
    ///   or its protocol-stack requirements are unmet (`'X' may not work in
    ///   EVENT: <reasons>`).
    /// - **Hint** when the command is legal but assumes a profile the file
    ///   does not confirm (`'X' assumes profile Y on the virtual server`),
    ///   driven either by the command's protocol namespace (`HTTP::` ⇒ HTTP)
    ///   or its own `event_requires.profiles`.
    ///
    /// Only fires inside a `when EVENT` block; `emit_irules_event_checks`
    /// supplies the enclosing `event`.
    #[allow(
        clippy::too_many_lines,
        reason = "event legality, protocol requirements, and profile hints intentionally produce one cohesive diagnostic"
    )]
    fn emit_irule1001_command_event_validity(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
        event: &str,
    ) {
        if self.check_gtm_dns_getter(cmd_name, args, arg_tokens, arg_single, cmd_tok, event) {
            return;
        }
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let Some(spec) = crate::environment_ingress::irules_context()
            .context()
            .resolve_spec(registry, cmd_name)
        else {
            return;
        };
        if event == "RULE_INIT"
            && let Some(diagnostic) =
                self.rule_init_observation(spec.name, args, arg_tokens, arg_single, cmd_tok)
        {
            self.result.diagnostics.push(diagnostic);
            return;
        }
        let events = event_registry();
        let profiles = profile_registry();
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let requirements = spec.event_requirements_for_args(&arg_refs);

        if registry.is_irules_call_legal_in_event(cmd_name, &arg_refs, event, events, profiles) {
            // Legal — only an informational profile hint may fire.  Namespace
            // profiles (`HTTP::respond` ⇒ HTTP) take precedence over the
            // command's own `event_requires.profiles`.
            let file_profiles: Vec<&str> = self
                .irules_file_profiles
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(String::as_str)
                .collect();
            let hint = (!requirements.matched_form)
                .then(|| {
                    cmd_name
                        .split_once("::")
                        .and_then(|(prefix, _)| profiles.get_namespace(prefix))
                        .and_then(|ns| {
                            profile_info_description(ns.profiles, &file_profiles, profiles)
                        })
                })
                .flatten()
                .or_else(|| {
                    requirements.requires.and_then(|req| {
                        profile_info_description(req.profiles, &file_profiles, profiles)
                    })
                });
            if let Some(info) = hint {
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::Irule1001,
                        cmd_tok.span,
                        format!("'{cmd_name}' {info}."),
                        Severity::Hint,
                    ));
            }
            return;
        }

        // A registry-declared call form can have a closed set of legal events
        // (for example, a read form that only has a live message in one event).
        // Report that exact contract before the broader layer/profile fallback.
        // This is entirely form-data-driven: the analyser does not name the
        // command or its selector words.
        if !requirements.only_in.is_empty() && !requirements.only_in.contains(&event) {
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::Irule1001,
                    cmd_tok.span,
                    format!(
                        "'{cmd_name}' cannot be used in {event}. Available in: {}.",
                        requirements.only_in.join(", ")
                    ),
                    Severity::Warning,
                ));
            return;
        }

        // Illegal — produce a detailed warning.
        if spec.excluded_events.contains(&event) {
            let valid = registry.irules_events_for_call(cmd_name, &arg_refs, events, profiles);
            let mut hint = String::new();
            if !valid.is_empty() {
                let shown: Vec<&str> = valid.iter().take(5).copied().collect();
                hint = format!(" Available in: {}", shown.join(", "));
                if valid.len() > 5 {
                    use std::fmt::Write as _;
                    let _ = write!(hint, " (+{} more)", valid.len() - 5);
                }
                hint.push('.');
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::Irule1001,
                    cmd_tok.span,
                    format!("'{cmd_name}' cannot be used in {event}.{hint}"),
                    Severity::Warning,
                ));
            return;
        }

        // Layer-based requirements — produce a reasoned warning.  An unknown
        // event has no props to explain, so emit the generic form.
        if let Some(req) = requirements.requires {
            let message = match events.get_props(event) {
                None => format!("'{cmd_name}' may not work in {event}."),
                Some(props) => {
                    let desc = missing_requirements_description(props, req, profiles);
                    format!("'{cmd_name}' may not work in {event}: {desc}.")
                }
            };
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::Irule1001,
                    cmd_tok.span,
                    message,
                    Severity::Warning,
                ));
        }
    }

    fn check_gtm_dns_getter(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
        event: &str,
    ) -> bool {
        if self.irule_module != Some(IruleModule::Gtm) {
            return false;
        }
        let release = self.library_versions.bigip_version.as_deref();
        let Some(build) = release.and_then(|release| gtm_scope_build(release, event)) else {
            return false;
        };
        let Some((args, _)) = literal_irules_args(args, arg_tokens, arg_single) else {
            return false;
        };
        match dns_name_getter(cmd_name, &args, release, self.irule_module, Some(event)) {
            DnsNameGetterValidity::Valid => true,
            DnsNameGetterValidity::Invalid => {
                self.result.diagnostics.push(Diagnostic::new(
                    DiagCode::Irule1001,
                    cmd_tok.span,
                    format!(
                        "The GTM rule loads with '{cmd_name}'. The call fails at runtime in {event} on BIG-IP {} build {}.",
                        build.release, build.build
                    ),
                    Severity::Warning,
                ));
                true
            }
            DnsNameGetterValidity::Unknown | DnsNameGetterValidity::NotGetter => false,
        }
    }

    fn rule_init_observation(
        &self,
        command_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
    ) -> Option<Diagnostic> {
        let release = self.library_versions.bigip_version.as_deref()?;
        let (literal_args, braced_args) = literal_irules_args(args, arg_tokens, arg_single)?;
        let evidence = tcl_registry::f5::evidence::rule_init_command_evidence(
            release,
            command_name,
            &literal_args,
            &braced_args,
        )?;
        let RuntimeFact::RuleInitCommand {
            load,
            runtime: RuleInitRuntimeOutcome::Failed(runtime_error),
            ..
        } = evidence.fact
        else {
            return None;
        };
        let load_status = match load {
            RuleInitLoadOutcome::Accepted => "without an mcpd warning".to_owned(),
            RuleInitLoadOutcome::AcceptedWithWarning(warning) => {
                format!("with mcpd warning '{warning}'")
            }
        };
        let error_category = runtime_error
            .split(" (line")
            .next()
            .unwrap_or(runtime_error);
        Some(Diagnostic::new(
            DiagCode::Irule1001,
            cmd_tok.span,
            format!(
                "'{command_name}' is accepted at load {load_status} and fails in RULE_INIT at runtime with {error_category} on BIG-IP {} build {}.",
                evidence.build.release, evidence.build.build
            ),
            Severity::Warning,
        ))
    }

    /// **IRULE5003.** `while {$var != 0} { incr var -1 }` can miss zero.
    ///
    /// The loop is the one whose iteration plan is a bare condition, read
    /// with its body off the plan's words
    /// ([`crate::value_transfer::resolved_iteration_plan`]); the body
    /// decrements the variable when a cell update the registry declares an
    /// integer increment of it adds a negative amount. An analyse with no
    /// registry reads the catalogue's, as the loop checks do.
    fn emit_irule5003_loop_bound_inequality(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        let registry = self
            .registry
            .as_deref()
            .unwrap_or_else(super::bounds_checks::default_registry);
        let head = cmd_name.strip_prefix("::").unwrap_or(cmd_name);
        let Some(plan) = crate::value_transfer::resolved_iteration_plan(registry, head, args)
        else {
            return;
        };
        let (tcl_registry::value_transfer::IterableKind::Condition(condition), Some(body)) =
            (plan.iterable, plan.body)
        else {
            return;
        };
        let (Some(tok), Some(condition), Some(body)) = (
            arg_tokens.get(condition.0),
            args.get(condition.0),
            args.get(body.body.0),
        ) else {
            return;
        };
        let Some(var_name) = find_loop_ne_zero(condition, self.lexer_config()) else {
            return;
        };
        if !body_decrements(body, &var_name, registry, self.lexer_config()) {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule5003,
                tok.span,
                format!(
                    "Loop condition '${var_name} != 0' can miss zero if decremented past it. \
                 Consider '${var_name} > 0'."
                ),
                Severity::Hint,
            ));
    }

    /// **IRULE5006.** A top-level-only command (`when` / `proc` /
    /// `priority` / `timing`) used inside a nested body.
    ///
    /// **Measurements §4c** — the rule compiler's ban is *lexical* and its
    /// scan recurses into **braced script literals**: `eval {proc …}` and
    /// `uplevel #0 {proc …}` (any level spelling, any nesting) inside a
    /// `when` body are rejected identically to bare `proc`. The analyser
    /// mirrors that through the generic `ArgRole::Body` recursion in
    /// [`super::commands`]: a braced `eval`/`uplevel` body is walked as a
    /// script with the enclosing event context intact, so this check fires
    /// on the nested `proc` with the same diagnostic as the bare form.
    /// Script text held in a variable escapes the scan — the non-literal
    /// body is not walked (this check abstains) and the realm state widens
    /// instead (see `widen_irules_dynamic_eval_bindings`).
    fn emit_irule5006_top_level_only(
        &mut self,
        cmd_name: &str,
        cmd_tok: Token,
        context: tcl_registry::events::IrulesExecutionContext,
    ) {
        let misplaced = self.registry.as_ref().is_some_and(|registry| {
            registry.irules_command_placement(cmd_name, context)
                == tcl_registry::events::IrulesCommandPlacement::RequiresTopLevel
        });
        if !misplaced {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule5006,
                cmd_tok.span,
                format!("'{cmd_name}' is only valid at the top level of an iRule."),
                Severity::Warning,
            ));
    }

    /// **IRULE5007.** An executable command used on iRules' declaration-only
    /// top level. The registry trait marks the complete allowed declaration
    /// surface; everything else must execute inside an event or procedure.
    fn emit_irule5007_top_level_executable(
        &mut self,
        cmd_name: &str,
        cmd_tok: Token,
        context: tcl_registry::events::IrulesExecutionContext,
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        if registry.irules_command_placement(cmd_name, context)
            != tcl_registry::events::IrulesCommandPlacement::RequiresEventOrProcedure
        {
            return;
        }
        self.result.diagnostics.push(crate::analyser::types::Diagnostic::new(
    DiagCode::Irule5007,
    cmd_tok.span,
    format!(
                "'{cmd_name}' is executable and cannot appear at iRules top level — use it inside a `when` block or a top-level `proc`."
            ),
    Severity::Warning,
));
    }

    pub(super) fn irules_execution_context(
        &self,
        scope_path: &[usize],
    ) -> tcl_registry::events::IrulesExecutionContext {
        use tcl_registry::events::IrulesExecutionContext;

        if self.current_event.is_some() {
            IrulesExecutionContext::EventBody
        } else if self.scope_path_in_proc_body(scope_path) {
            IrulesExecutionContext::ProcedureBody
        } else if self.body_depth == 0 {
            IrulesExecutionContext::TopLevel
        } else {
            IrulesExecutionContext::InvalidNestedBody
        }
    }

    /// Resolve one source-aware, top-level event declaration without checking
    /// whether its event selector is known. This preserves IRULE1002's job:
    /// it reports a valid declaration whose selector is unknown, while the
    /// executable inventories reject that same declaration.
    fn irules_event_declaration_shape(
        &self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) -> Option<tcl_registry::events::IrulesTopLevelDeclaration> {
        if self.body_depth != 0 {
            return None;
        }
        let registry = self.registry.as_deref()?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let closed = tcl_registry::events::closed_braced_argument_words(
            &self.source,
            arg_tokens,
            arg_single,
        )?;
        let arguments = tcl_registry::events::IrulesDeclarationArguments::new(
            &words, arg_tokens, arg_single, &closed,
        )?;
        registry.irules_top_level_declaration_shape(cmd_name, arguments)
    }

    /// The document's `(event, body texts)` index for IRULE4003, built once
    /// per analysis run.
    ///
    /// Structural, not textual: [`collect_event_bodies`] uses the shared
    /// top-level, offset-resolved event-handler boundary owner.  A byte scan
    /// for `\bwhen\s+[A-Z_][A-Z0-9_]*` matches anywhere in the file, so a
    /// `when` inside a `#` comment or a string literal invents a phantom event
    /// block, and it needs its own `priority` / `timing` skip and brace matcher
    /// that the registry's argument roles already describe.
    fn irules_event_bodies(&mut self) -> &[(String, Vec<String>)] {
        if self.irules_event_bodies.is_none() {
            let bodies = collect_event_bodies(
                &self.source,
                self.registry.as_deref(),
                &self.head_identities,
            );
            self.irules_event_bodies = Some(bodies);
        }
        self.irules_event_bodies.as_deref().unwrap_or_default()
    }

    /// **IRULE1002.** `when` references an unknown iRules event name.
    /// Only literal event names are validated (`$var` / `[cmd]` skipped).
    fn emit_irule1002_unknown_event(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) {
        if !matches!(
            self.irules_event_declaration_shape(cmd_name, args, arg_tokens, arg_single),
            Some(tcl_registry::events::IrulesTopLevelDeclaration::Event { .. })
        ) {
            return;
        }
        let (Some(event_name), Some(tok)) = (args.first(), arg_tokens.first()) else {
            return;
        };
        if matches!(tok.kind, TokenType::Var | TokenType::Cmd) {
            return;
        }
        if event_registry().is_known(event_name) {
            // Known event — check the declared BIG-IP version range
            // (explicit data, or the 15.0 axis baseline) against the
            // session's target release (the oldest-supported default when
            // nothing pins it).
            let target = self.library_versions.bigip_version.clone().or_else(|| {
                tcl_dialect::VersionKey::BigipVersion
                    .default_version()
                    .map(str::to_owned)
            });
            if let Some(target) = target
                && let Some(lifecycle) = event_registry().event_lifecycle(event_name)
                && !lifecycle.available_at(Some(&target))
            {
                // Retirement is exclusive: `retired: 10.0.0` means the event
                // is gone *from* 10.0.0, so the surviving range ends one
                // release earlier and is described as "before" it.
                let range = match (lifecycle.introduced, lifecycle.retired) {
                    (Some(min), Some(retired)) => {
                        format!("BIG-IP {min} up to (not including) {retired}")
                    }
                    (Some(min), None) => format!("BIG-IP {min} and later"),
                    (None, Some(retired)) => {
                        format!("BIG-IP releases before {retired}")
                    }
                    (None, None) => "an unknown BIG-IP range".to_owned(),
                };
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::Irule1002,
                        tok.span,
                        format!(
                            "iRules event '{event_name}' exists in {range}, but the target \
                         release is {target}."
                        ),
                        Severity::Warning,
                    ));
            }
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule1002,
                tok.span,
                format!("Unknown iRules event '{event_name}'. Check the event name spelling."),
                Severity::Warning,
            ));
    }

    /// **IRULE2003.** Unsafe iRules command (context escalation).
    fn emit_irule2003_unsafe_command(&mut self, cmd_name: &str, cmd_tok: Token) {
        let is_unsafe = self
            .registry
            .as_ref()
            .is_some_and(|r| r.is_unsafe(cmd_name));
        if !is_unsafe {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule2003,
                cmd_tok.span,
                format!("'{cmd_name}' is unsafe in iRules and may allow context escalation"),
                Severity::Error,
            ));
    }

    /// **IRULE3102.** `HTTP::path` / `HTTP::uri` / `HTTP::query` getter
    /// used without `-normalized`.  Analyser-level per-command check that
    /// fires in `tcl diag` and the LSP (the flow-path getter scan in
    /// `irules_checks.rs` is a separate surface).  Reuses
    /// the shared getter-form predicate so the trigger stays
    /// single-sourced.
    fn emit_irule3102_unnormalised_getter(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: Token,
    ) {
        let fires = self.registry.as_ref().is_some_and(|registry| {
            crate::irules_checks::is_unnormalised_getter(
                registry,
                cmd_name,
                args,
                self.library_versions.bigip_version.as_deref(),
            )
        });
        if !fires {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule3102,
                cmd_tok.span,
                crate::irules_checks::format_message(cmd_name),
                Severity::Warning,
            ));
    }

    /// A fresh procedure frame containing only the getter assignment, scalar
    /// copies, local logs, and an empty return has no other observer of the value.
    /// An event body has connection-scoped cells and cannot use this proof.
    pub(super) fn analyse_irules_proc_body(
        &mut self,
        body: &str,
        token: Token,
        scope_path: &[usize],
    ) {
        let start = self.result.diagnostics.len();
        self.analyse_body(body, token, scope_path);
        if !self.profile.is_irules()
            || token.kind != TokenType::Str
            || !self.safe_interp_stack.is_empty()
            || self
                .declared_commands
                .as_ref()
                .is_some_and(|surface| !surface.is_empty())
            || self.command_resolution_namespace(scope_path) != "::"
            || !self.result.diagnostics[start..]
                .iter()
                .any(|item| item.code == DiagCode::Irule3102)
        {
            return;
        }
        let Some(getter) = self.log_only_proc_getter(body, token) else {
            return;
        };
        if let Some(index) = self.result.diagnostics[start..]
            .iter()
            .position(|item| item.code == DiagCode::Irule3102 && item.span == getter)
        {
            self.result.diagnostics.remove(start + index);
        }
    }

    fn log_only_proc_getter(&mut self, body: &str, token: Token) -> Option<tcl_lexer::Span> {
        let config = self.lexer_config();
        let offset = token.span.start() + u32::from(token.content_offset);
        self.source.get(offset as usize..)?.strip_prefix(body)?;
        let body = crate::segmenter::segment_commands_with_offset_and_config(body, offset, config);
        let [assignment, uses @ .., exit] = body.as_slice() else {
            return None;
        };
        let registry = self.registry.clone()?;
        let [_, value] = assignment.arg_tokens() else {
            return None;
        };
        if literal_command_head(assignment).and_then(|name| registry.get(name)?.lowering_hook)
            != Some(LoweringHookId::Set)
            || literal_command_head(exit).and_then(|name| registry.get(name)?.lowering_hook)
                != Some(LoweringHookId::Return)
            || !exit.args().is_empty()
            || assignment.arg_single_token() != [true, true]
            || value.kind != TokenType::Cmd
        {
            return None;
        }
        let name = literal_local_target(assignment)?;
        if !only_local_logs_and_copies(uses, &self.cached_source_map(), &registry, name) {
            return None;
        }
        let getter = self.literal_getter_substitution(*value)?;
        let getter_name = getter.name();
        if !crate::irules_checks::is_unnormalised_getter(
            &registry,
            getter_name,
            getter.args(),
            self.library_versions.bigip_version.as_deref(),
        ) {
            return None;
        }
        let trust = self.whole_file_command_trust()?;
        // Include the procedure definer in the binding proof: a replaced
        // definer could run its body in a frame whose cells already escape.
        (!trust.assignment_may_be_traced()
            && !trust.has_dynamic_mutation()
            && !trust.rebinds_builtins()
            && !trust.changes_command_resolution())
        .then_some(getter.argv[0].span)
    }

    /// Preserve the original representation when the getter result is used
    /// directly as a log message. The taint check for that log still runs.
    fn suppress_irule3102_for_direct_log_message(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
    ) {
        if !matches!(cmd_tok.kind, TokenType::Esc | TokenType::Str) {
            return;
        }
        let [facility, message] = arg_tokens else {
            return;
        };
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let head = self
            .head_identities
            .head_words(cmd_name, cmd_tok.span.start());
        if !crate::irules_checks::direct_log_message(
            registry,
            head.resolved,
            args,
            &[facility.kind, message.kind],
            arg_single,
        ) {
            return;
        }
        let Some(getter) = self.literal_getter_substitution(*message) else {
            return;
        };
        if !crate::irules_checks::is_unnormalised_getter(
            registry,
            getter.name(),
            getter.args(),
            self.library_versions.bigip_version.as_deref(),
        ) {
            return;
        }
        let getter_head = getter.argv[0];
        if let Some(index) = self
            .result
            .diagnostics
            .iter()
            .rposition(|item| item.code == DiagCode::Irule3102 && item.span == getter_head.span)
        {
            self.result.diagnostics.remove(index);
        }
    }

    fn literal_getter_substitution(&self, token: Token) -> Option<SegmentedCommand> {
        let wrapped = tcl_lexer::word_span_at(&self.source, token.span);
        let body = self
            .source
            .get(wrapped.as_range())?
            .strip_prefix('[')?
            .strip_suffix(']')?;
        let mut commands = crate::segmenter::segment_commands_with_offset_and_config(
            body,
            token.span.start() + u32::from(token.content_offset),
            self.lexer_config(),
        );
        let [getter] = commands.as_slice() else {
            return None;
        };
        literal_command_head(getter)?;
        getter.args().is_empty().then(|| commands.remove(0))
    }

    /// **IRULE1003.** Deprecated iRules event referenced by `when`.
    fn emit_irule1003_deprecated_event(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) {
        if !matches!(
            self.irules_event_declaration_shape(cmd_name, args, arg_tokens, arg_single),
            Some(tcl_registry::events::IrulesTopLevelDeclaration::Event { .. })
        ) {
            return;
        }
        let (Some(event_name), Some(tok)) = (args.first(), arg_tokens.first()) else {
            return;
        };
        let target = self.library_versions.bigip_version.clone().or_else(|| {
            tcl_dialect::VersionKey::BigipVersion
                .default_version()
                .map(str::to_owned)
        });
        if !is_deprecated_event(event_name, target.as_deref()) {
            return;
        }
        let since = event_registry()
            .event_lifecycle(event_name)
            .and_then(|life| life.deprecated)
            .map_or_else(String::new, |release| format!(" as of BIG-IP {release}"));
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule1003,
                tok.span,
                format!("'{event_name}' event is deprecated{since}."),
                Severity::Warning,
            ));
    }

    /// **IRULE1004.** An event-handler command whose registry policy requires
    /// an explicit priority has omitted its priority keyword.
    fn emit_irule1004_event_handler_missing_priority(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
    ) {
        if !matches!(
            self.irules_event_declaration_shape(cmd_name, args, arg_tokens, arg_single),
            Some(tcl_registry::events::IrulesTopLevelDeclaration::Event { .. })
        ) {
            return;
        }
        let Some(policy) = self
            .registry
            .as_deref()
            .and_then(|registry| registry.event_handler_priority(cmd_name))
        else {
            return;
        };
        if !policy.warn_when_implicit || args.iter().skip(1).any(|arg| arg == policy.keyword) {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule1004,
                cmd_tok.span,
                format!(
                    "'{cmd_name}' missing an explicit {}. Add '{} <N>' to control execution order.",
                    policy.keyword, policy.keyword,
                ),
                Severity::Hint,
            ));
    }

    /// **IRULE5001.** Ungated `log` in a high-frequency event.
    ///
    /// "Ungated" is the load-bearing word. The message tells the author to
    /// put the call behind a debug flag, so a `log` that already sits behind
    /// one is not reported — a check that survives its own recommended fix
    /// teaches the reader to ignore it. [`Self::irules_debug_gate_opens`]
    /// decides what counts as a gate and `irules_debug_gate_depth` carries
    /// that decision down into every nested body.
    fn emit_irule5001_ungated_log(&mut self, cmd_name: &str, cmd_tok: Token, event: Option<&str>) {
        if cmd_name != "log" || self.irules_debug_gate_depth > 0 {
            return;
        }
        let Some(event) = event else { return };
        if !is_hot_event(event) {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule5001,
                cmd_tok.span,
                format!(
                    "'log' in {event} fires on every request. \
                 Set a debug flag in CLIENT_ACCEPTED (e.g. set debug 0) and gate with \
                 if {{$debug}} {{...}}."
                ),
                Severity::Hint,
            ));
    }

    /// Whether this command's bodies run only when a debug flag says so —
    /// the gate IRULE5001 tells the author to add.
    ///
    /// Registry-driven. The command must select its bodies by a decision
    /// rather than by iteration — [`Traits::CONTROL_FLOW`] without
    /// [`Traits::HAS_LOOP_BODY`], which leaves `if`, `switch`, and `try` —
    /// and one of the words it evaluates rather than executes must read a
    /// debug flag: a `static::` variable, or a name assigned by an event that
    /// runs less often than once per request (`set debug 0` in `RULE_INIT`,
    /// the pair the message prescribes).
    ///
    /// A loop is excluded because its selector is a sequence, not a
    /// decision: `foreach ip $static::allowlist` iterates a `static::` list
    /// without saying anything about debugging, and treating it as a gate
    /// would silence the hint for every `log` in the body.
    ///
    /// Every arm of a gating command counts, `else` included. A `log`
    /// reached only through a decision made on a debug flag is gated
    /// whichever way that decision went, and over-suppressing is the safe
    /// direction for a hint whose whole complaint is a missing gate.
    pub(super) fn irules_debug_gate_opens(&mut self, cmd_name: &str, args: &[String]) -> bool {
        // Cheap gates first: only an iRules event body can hold the `log`
        // this suppresses, and a command that selects a body from a
        // selector has at least those two words.
        if args.len() < 2 || self.current_event.is_none() || !self.profile.is_irules() {
            return false;
        }
        let Some(selectors) = self.irules_branch_selector_words(cmd_name, args) else {
            return false;
        };
        if selectors.iter().any(|word| mentions_static_variable(word)) {
            return true;
        }
        let config = self.lexer_config();
        let flags = self.irules_debug_flag_names();
        flags.iter().any(|flag| {
            selectors
                .iter()
                .any(|word| var_referenced_in(flag, word, config))
        })
    }

    /// The words a branch-selecting command evaluates to choose *which* of
    /// its bodies run — the arguments it neither executes as a script nor
    /// takes as a variable name to write. `None` when the command iterates
    /// its body rather than selecting it, or does not select a body at all.
    ///
    /// Dropping the [`ArgRole::VarWrite`] words is what keeps a command whose
    /// body always runs from opening a gate. `catch` is the case: its body is
    /// unconditional and its only other arguments are the result and options
    /// variables, so `catch { log local0. hi } static::err` names a
    /// `static::` variable without any decision reading one. Together with
    /// the loop exclusion this leaves `if`, `switch`, and `case` — every one
    /// of them a command all of whose bodies are selected — so a gate never
    /// spans a body that runs regardless.
    fn irules_branch_selector_words(&self, cmd_name: &str, args: &[String]) -> Option<Vec<String>> {
        let registry = self.registry.as_deref()?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let traits = registry.invocation_traits(
            cmd_name,
            &words,
            Some(self.analysis_context().context().authoring_query()),
        );
        if !traits.contains(Traits::CONTROL_FLOW) || traits.contains(Traits::HAS_LOOP_BODY) {
            return None;
        }
        let bodies = registry.arg_indices_for_role(cmd_name, &words, ArgRole::Body);
        let written = registry.arg_indices_for_role(cmd_name, &words, ArgRole::VarWrite);
        Some(
            words
                .iter()
                .enumerate()
                .filter(|(index, _)| !bodies.contains(index) && !written.contains(index))
                .map(|(_, word)| (*word).to_owned())
                .collect(),
        )
    }

    /// Every variable name assigned by an event that runs less often than
    /// once per request — the debug flags a hot-event `log` can be gated on.
    /// Built once per source and memoised beside
    /// [`Self::irules_event_bodies`], which supplies its input.
    fn irules_debug_flag_names(&mut self) -> &[String] {
        if self.irules_debug_flags.is_none() {
            let config = self.lexer_config();
            let bodies = self.irules_event_bodies().to_vec();
            let flags = self.registry.clone().map_or_else(Vec::new, |registry| {
                collect_debug_flag_names(&registry, &bodies, config)
            });
            self.irules_debug_flags = Some(flags);
        }
        self.irules_debug_flags.as_deref().unwrap_or_default()
    }

    /// **IRULE4001.** Write to a `static::` variable outside `RULE_INIT`.
    fn emit_irule4001_static_write(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: Token,
        event: Option<&str>,
    ) {
        if event == Some("RULE_INIT") {
            return;
        }
        let Some(var_name) = static_var_from_set(cmd_name, args) else {
            return;
        };
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule4001,
                cmd_tok.span,
                format!(
                    "Writing to '{var_name}' outside RULE_INIT is dangerous. \
                 static:: variables are shared across all connections; \
                 concurrent writes can cause race conditions."
                ),
                Severity::Warning,
            ));
    }

    /// **IRULE4003.** Variable scoping concern across `when` events.
    fn emit_irule4003_var_scope(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: Token,
        event: Option<&str>,
    ) {
        if cmd_name != "set" {
            return;
        }
        let Some(event) = event else { return };
        if event == "RULE_INIT" {
            return;
        }
        // Must be a write (`set var value`), not a read (`set var`).
        if args.len() < 2 {
            return;
        }
        let var_name = &args[0];
        // static:: handled by IRULE4001/4002; global ::vars skipped.
        if var_name.starts_with("static::") || var_name.starts_with("::") {
            return;
        }

        let events = event_registry();
        let config = self.lexer_config();
        let concerns: Vec<String> = {
            let blocks = self.irules_event_bodies();
            let mut concerns: Vec<String> = Vec::new();
            for (other_event, bodies) in blocks {
                if other_event == event {
                    continue;
                }
                if bodies
                    .iter()
                    .any(|body| var_referenced_in(var_name, body, config))
                    && let Some(note) = events.variable_scope_note(event, other_event)
                {
                    concerns.push(note);
                }
            }
            concerns
        };
        if concerns.is_empty() {
            return;
        }
        let mut msg = format!("Variable '{var_name}': {}", concerns[0]);
        if concerns.len() > 1 {
            msg = format!("{msg}; {}", concerns[1..].join("; "));
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::Irule4003,
                cmd_tok.span,
                msg,
                Severity::Hint,
            ));
    }

    /// **IRULE6001.** Global namespace variable usage (CMP pinning).
    fn emit_irule6001_global_var(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        cmd_tok: Token,
        event: Option<&str>,
    ) {
        // `global varname` — imports from the global namespace.
        if cmd_name == "global"
            && let Some(var_name) = args.first()
        {
            let static_name = format!("static::{var_name}");
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::Irule6001,
                    cmd_tok.span,
                    format!(
                        "'global {var_name}' imports from the global namespace, \
                     forcing CMP compatibility mode and pinning the virtual server \
                     to a single TMM. Use '{static_name}' instead."
                    ),
                    Severity::Warning,
                ));
            return;
        }

        // Every argument the registry resolves as a variable *write* for this
        // concrete call — `set ::var`, `incr ::var`, `catch {…} ::err`,
        // `lassign $l ::a ::b`, `regexp $re $s ::m`, `scan $s $f ::v`, …
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let writes = var_write_indices(&registry, cmd_name, args);
        let destroys = destroys_variables(&registry, cmd_name, args);
        for idx in writes {
            let Some(word) = args.get(idx) else { continue };
            let fix_span = arg_tokens.get(idx).map_or(cmd_tok.span, |t| t.span);
            if let Some(bare) = word.strip_prefix("::") {
                let var_name = word.as_str();
                let static_name = format!("static::{bare}");
                self.result.diagnostics.push(
                    crate::analyser::types::Diagnostic::new(
                        DiagCode::Irule6001,
                        fix_span,
                        format!(
                            "Global namespace variable '{var_name}' forces CMP compatibility \
                         mode, pinning the virtual server to a single TMM. \
                         Use '{static_name}' instead."
                        ),
                        Severity::Warning,
                    )
                    .with_fixes(vec![CodeFix {
                        span: fix_span,
                        new_text: static_name.clone(),
                        description: format!("Replace '{var_name}' with '{static_name}'"),
                        // IRULE6001: `static::` variables have per-TMM storage and a
                        // different lifetime from a global — the CMP fix, and a change of
                        // where the value lives.
                        safety: crate::irules_checks::FixSafety::RequiresReview,
                    }]),
                );
                continue;
            }
            // Implicit globals in RULE_INIT: `set var value` (no `::`) is
            // global because RULE_INIT executes at the global namespace
            // scope.  A destroyer names a variable it removes, so it creates
            // no implicit global.
            if event != Some("RULE_INIT") || destroys || word.starts_with("static::") {
                continue;
            }
            let bare = word.as_str();
            let static_name = format!("static::{bare}");
            self.result.diagnostics.push(
                crate::analyser::types::Diagnostic::new(
                    DiagCode::Irule6001,
                    fix_span,
                    format!(
                        "'{bare}' in RULE_INIT is implicitly global — RULE_INIT \
                     runs at the global namespace scope. This forces CMP \
                     compatibility mode, pinning the virtual server to a \
                     single TMM. Use '{static_name}' instead."
                    ),
                    Severity::Warning,
                )
                .with_fixes(vec![CodeFix {
                    span: fix_span,
                    new_text: static_name.clone(),
                    description: format!("Replace '{bare}' with '{static_name}'"),
                    // IRULE6001: as above.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                }]),
            );
        }
    }
}

/// Every `(event name, body texts)` pair in `source`, keyed by the registry
/// rather than by the word `when`.
///
/// The shared owner accepts only top-level commands whose effective binding at
/// that absolute offset carries [`Traits::IS_EVENT_HANDLER`]. Invalid nested
/// handlers, inert data, and unavailable command-table mutations therefore
/// cannot enter the cross-event inventory. Non-literal event names are already
/// rejected by that owner. Its caller-supplied profile preserves the TMM `}{`
/// ghost separator.
fn collect_event_bodies(
    source: &str,
    registry: Option<&CommandRegistry>,
    resolver: &dyn tcl_registry::events::CommandHeadResolver,
) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let Some(registry) = registry else { return out };
    let events = tcl_registry::events::EventRegistry::build();
    for handler in tcl_registry::events::top_level_when_handlers_with_registry_and_head_resolver(
        source, registry, resolver,
    ) {
        if !events.is_known(&handler.event) {
            continue;
        }
        let Some(body) = source.get(handler.body_span.as_range()) else {
            continue;
        };
        if let Some(entry) = out.iter_mut().find(|(name, _)| name == &handler.event) {
            entry.1.push(body.to_owned());
        } else {
            out.push((handler.event, vec![body.to_owned()]));
        }
    }
    out
}

/// How deep the debug-flag scan descends into a setup event's nested bodies.
/// Such an event assigns its flag at or near the top level, so the cap costs
/// nothing real and keeps a pathological file from turning a hint into a
/// walk.
const MAX_DEBUG_FLAG_SCAN_DEPTH: u32 = 4;

/// Whether `word` reads a `static::` variable.
///
/// A substring test rather than a parse, deliberately: the namespace
/// qualifier is unambiguous inside an expression word, it catches
/// `$static::debug`, `${static::debug}` and `[info exists static::debug]`
/// alike, and the only cost of a false positive is a silenced hint.
fn mentions_static_variable(word: &str) -> bool {
    word.contains("static::")
}

/// Every variable name assigned inside an event body that runs **less often
/// than once per request** — `RULE_INIT` at load, `CLIENT_ACCEPTED` once per
/// connection. Those are the two the message names, and the registry's
/// multiplicity axis is what distinguishes them from per-request state: a
/// variable the request path sets itself is not an out-of-band debug switch,
/// so gating on one is not gating at all.
fn collect_debug_flag_names(
    registry: &CommandRegistry,
    bodies: &[(String, Vec<String>)],
    config: tcl_lexer::LexerConfig,
) -> Vec<String> {
    let events = event_registry();
    let mut names = std::collections::BTreeSet::new();
    for (event, texts) in bodies {
        if !matches!(
            events.event_multiplicity(event),
            "init" | "once_per_connection"
        ) {
            continue;
        }
        for text in texts {
            collect_written_variable_names(registry, text, config, 0, &mut names);
        }
    }
    names.into_iter().collect()
}

/// Recursive half of [`collect_debug_flag_names`]: every `VarWrite`-role
/// argument of every command in `script`, then the same over any word the
/// registry says the command executes as a script.
fn collect_written_variable_names(
    registry: &CommandRegistry,
    script: &str,
    config: tcl_lexer::LexerConfig,
    depth: u32,
    names: &mut std::collections::BTreeSet<String>,
) {
    if depth >= MAX_DEBUG_FLAG_SCAN_DEPTH {
        return;
    }
    let map = tcl_lexer::SourceMap::new(script);
    for command in tcl_syntax::event_handler::script_commands(script, config) {
        let Some(head) = command.words.first().and_then(|word| word.first()) else {
            continue;
        };
        let cmd_name = tcl_syntax::naming::canonical_written_command(map.token_text(*head));
        let args: Vec<String> = command.words[1..]
            .iter()
            .map(|word| map.token_text(word[0]).to_owned())
            .collect();
        for index in var_write_indices(registry, &cmd_name, &args) {
            if command.words[1..]
                .get(index)
                .is_some_and(|word| literal_variable_name_word(word))
                && let Some(name) = args.get(index)
            {
                names.insert(name.clone());
            }
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let clause_list = case_list_clause_index(registry, &cmd_name, &words);
        for index in registry.arg_indices_for_role(&cmd_name, &words, ArgRole::Body) {
            let Some(body) = args.get(index) else {
                continue;
            };
            if clause_list == Some(index) {
                for arm in case_list_arm_scripts(registry, &cmd_name, &words, body) {
                    collect_written_variable_names(registry, &arm, config, depth + 1, names);
                }
            } else {
                collect_written_variable_names(registry, body, config, depth + 1, names);
            }
        }
    }
}

/// The index of a clause-list word — `switch`'s and `case`'s single braced
/// `{pat body …}` argument — among a command's arguments, if it has one.
fn case_list_clause_index(
    registry: &CommandRegistry,
    cmd_name: &str,
    words: &[&str],
) -> Option<usize> {
    let dialect = registry
        .profile()
        .map(tcl_dialect::DialectProfile::surface_query);
    registry
        .case_invocation(cmd_name, words, dialect)
        .and_then(|(_, invocation)| invocation.clause_list_index)
}

/// The arm scripts inside a clause-list word.
///
/// A clause list carries the `ArgRole::Body` role, but it is not itself a
/// script: `{high {set debug 1} default {set debug 0}}` is a pattern/body
/// sequence, and reading it as one script makes each *pattern* a command head
/// and hides every assignment in an arm. The clause layout belongs to the
/// registry's case-list descriptor, so ask it rather than splitting here.
fn case_list_arm_scripts(
    registry: &CommandRegistry,
    cmd_name: &str,
    words: &[&str],
    clause_list: &str,
) -> Vec<String> {
    let dialect = registry
        .profile()
        .map(tcl_dialect::DialectProfile::surface_query);
    let Some((case, _)) = registry.case_invocation(cmd_name, words, dialect) else {
        return Vec::new();
    };
    let shape = tcl_syntax::case_list::CaseListShape {
        clause_flags: case.clause_flags,
        clause_value_flags: case.clause_value_flags,
    };
    tcl_syntax::case_list::split_case_list(clause_list, &shape)
        .iter()
        .filter_map(|clause| clause.body)
        .filter_map(|body| clause_list.get(body.content_range()).map(str::to_owned))
        .collect()
}

/// Whether a word is a literal variable name rather than one built at run
/// time (`set $prefix.flag 1`). Only a literal name can be matched against a
/// later `$flag` read, so only a literal one is a usable debug flag.
fn literal_variable_name_word(word: &[Token]) -> bool {
    matches!(word, [token] if token.kind == TokenType::Esc)
}

/// Is `$var_name` referenced in *body*?  Matches any `$` reference whose
/// name is exactly `var_name`: `$name`, `${name}` or `$name(index)`.
fn var_referenced_in(var_name: &str, body: &str, config: tcl_lexer::LexerConfig) -> bool {
    body.match_indices('$').any(|(dollar, _)| {
        tcl_lexer::var_ref_extent(body.as_bytes(), dollar, config)
            .is_some_and(|extent| extent.name_in(body) == var_name)
    })
}

/// Find the first `$var != 0` / `$var ne 0` / `0 != $var` / `0 ne $var`
/// comparison and return the bare variable name.  Uses leftmost-match,
/// alternation-A-then-B order.
fn find_loop_ne_zero(condition: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    let b = condition.as_bytes();
    for i in 0..b.len() {
        if let Some(name) = match_dollar_ne_zero(b, i, config) {
            return Some(name);
        }
        if let Some(name) = match_zero_ne_dollar(b, i, config) {
            return Some(name);
        }
    }
    None
}

/// The `$name` / `${name}` scalar read at `p` whose name is one or more word
/// bytes, with the offset one past it.
fn word_scalar_read(b: &[u8], p: usize, config: tcl_lexer::LexerConfig) -> Option<(String, usize)> {
    let extent = tcl_lexer::var_ref_extent(b, p, config)
        .filter(|extent| extent.is_complete() && extent.index.is_none())?;
    let name = &b[extent.name.clone()];
    (!name.is_empty() && name.iter().copied().all(is_word_byte))
        .then(|| (String::from_utf8_lossy(name).into_owned(), extent.end))
}

/// `\$\{?(\w+)\}? \s* (?:!=|ne) \s* 0`
fn match_dollar_ne_zero(b: &[u8], p: usize, config: tcl_lexer::LexerConfig) -> Option<String> {
    let (name, mut p) = word_scalar_read(b, p, config)?;
    p = skip_ws(b, p);
    p = match_ne_op(b, p)?;
    p = skip_ws(b, p);
    (b.get(p) == Some(&b'0')).then_some(name)
}

/// `0 \s* (?:!=|ne) \s* \$\{?(\w+)\}?`
fn match_zero_ne_dollar(b: &[u8], mut p: usize, config: tcl_lexer::LexerConfig) -> Option<String> {
    if b.get(p)? != &b'0' {
        return None;
    }
    p += 1;
    p = skip_ws(b, p);
    p = match_ne_op(b, p)?;
    p = skip_ws(b, p);
    word_scalar_read(b, p, config).map(|(name, _)| name)
}

/// Match `!=` or `ne`, returning the position past the operator.
fn match_ne_op(b: &[u8], p: usize) -> Option<usize> {
    let is_ne = (b.get(p) == Some(&b'!') && b.get(p + 1) == Some(&b'='))
        || (b.get(p) == Some(&b'n') && b.get(p + 1) == Some(&b'e'));
    is_ne.then_some(p + 2)
}

/// Whether a command in `body`, at any depth, decrements `var_name`: the
/// registry's integer cell update of it, over literal words, adding a
/// negative amount ([`super::bounds_checks::command_increment`]).
fn body_decrements(
    body: &str,
    var_name: &str,
    registry: &CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
) -> bool {
    super::bounds_checks::any_command_recursive(body, Some(registry), lexer_config, &mut |cmd| {
        super::bounds_checks::command_increment(cmd, var_name, registry, lexer_config)
            .is_some_and(|amount| amount < 0)
    })
}

fn skip_ws(b: &[u8], mut p: usize) -> usize {
    while p < b.len() && is_ws(b[p]) {
        p += 1;
    }
    p
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn is_word_byte(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(source: &str) -> Vec<(String, String)> {
        let mut a = Analyser::new();
        let res = a.analyse(source, "f5-irules");
        res.diagnostics
            .iter()
            .filter(|d| d.code.as_str().starts_with("IRULE"))
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    fn has(source: &str, code: &str) -> bool {
        codes(source).iter().any(|(c, _)| c == code)
    }

    #[test]
    fn irule1004_is_quiet_for_bigip_default_priority() {
        // BIG-IP gives every `when` handler priority 500 when the clause is
        // omitted, so a bare handler is valid and must not produce a hint.
        assert!(!has("when HTTP_REQUEST { set x 1 }", "IRULE1004"));
    }

    #[test]
    fn irule1004_suppressed_with_explicit_priority() {
        assert!(!has(
            "when HTTP_REQUEST priority 100 { set x 1 }",
            "IRULE1004"
        ));
    }

    #[test]
    fn irule1002_fires_for_unknown_event() {
        assert!(has("when BOGUS_EVENT { log local0. hi }", "IRULE1002"));
    }

    #[test]
    fn irule1002_keeps_valid_unknown_events_but_ignores_non_braced_bodies() {
        assert!(has("when BOGUS_EVENT priority 200 {}", "IRULE1002"));
        for source in [
            "when BOGUS_EVENT bare_body",
            "when BOGUS_EVENT \"quoted body\"",
        ] {
            assert!(
                !has(source, "IRULE1002"),
                "a non-declaration must not report an event selector: {source}"
            );
        }
    }

    #[test]
    fn unknown_event_body_is_inert_except_for_irule1002() {
        let got = codes("when BOGUS_EVENT { log local0. hi; HTTP::uri }");
        let irules: Vec<_> = got
            .iter()
            .map(|(code, _)| code.as_str())
            .filter(|code| code.starts_with("IRULE"))
            .collect();
        assert_eq!(irules, ["IRULE1002"]);
    }

    #[test]
    fn irule1002_quiet_for_known_event() {
        assert!(!has("when HTTP_REQUEST { set x 1 }", "IRULE1002"));
    }

    #[test]
    fn irule3102_fires_for_unnormalised_getter() {
        assert!(has("when HTTP_REQUEST { set u [HTTP::uri] }", "IRULE3102"));
    }

    #[test]
    fn irule3102_quiet_with_normalized_flag() {
        assert!(!has(
            "when HTTP_REQUEST { set u [HTTP::uri -normalized] }",
            "IRULE3102"
        ));
    }

    #[test]
    fn irule3102_fires_for_getter_nested_in_argument() {
        assert!(has(
            "when HTTP_REQUEST { HTTP::respond 200 content [HTTP::query] }",
            "IRULE3102"
        ));
    }

    #[test]
    fn irule2003_fires_for_unsafe_command() {
        let cs = codes("when HTTP_REQUEST { uplevel 1 { set x 1 } }");
        assert!(cs.iter().any(|(c, _)| c == "IRULE2003"));
    }

    #[test]
    fn irule1003_fires_for_deprecated_event() {
        assert!(has("when AUTH_SUCCESS { log local0. hi }", "IRULE1003"));
    }

    #[test]
    fn irule1003_quiet_for_live_event() {
        assert!(!has("when HTTP_REQUEST { set x 1 }", "IRULE1003"));
    }

    #[test]
    fn irule2101_fires_for_regexp_in_hot_event() {
        assert!(has(
            "when HTTP_REQUEST { regexp {^/a} [HTTP::uri] }",
            "IRULE2101"
        ));
    }

    #[test]
    fn irule2101_quiet_outside_hot_event() {
        assert!(!has("when CLIENT_DATA { regexp {^/a} $x }", "IRULE2101"));
    }

    #[test]
    fn irule5001_fires_for_log_in_hot_event() {
        assert!(has("when HTTP_REQUEST { log local0. hi }", "IRULE5001"));
    }

    #[test]
    fn irule5001_quiet_for_log_gated_on_static_flag() {
        // The fix the message prescribes has to clear the diagnostic; a
        // check that survives its own advice teaches the reader to ignore it.
        assert!(!has(
            "when HTTP_REQUEST { if {$static::debug} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_log_gated_on_braced_static_flag() {
        assert!(!has(
            "when HTTP_REQUEST { if {${static::debug}} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_log_gated_on_static_existence_check() {
        assert!(!has(
            "when HTTP_REQUEST { if {[info exists static::debug]} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_in_nested_body_under_a_static_gate() {
        // Nested bodies inherit the gate: the `log` is still reached only
        // when the flag is set.
        assert!(!has(
            "when HTTP_REQUEST { if {$static::debug} { \
             if {[HTTP::uri] eq \"/a\"} { log local0. hi } } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_in_else_arm_of_a_static_gate() {
        // Whichever way a decision made on a debug flag goes, the `log` is
        // gated on that flag; over-suppressing is the safe direction here.
        assert!(!has(
            "when HTTP_REQUEST { if {$static::quiet} { set x 1 } else { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_log_gated_on_a_switch_arm() {
        assert!(!has(
            "when HTTP_REQUEST { switch $static::level { high { log local0. hi } } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_flag_set_in_rule_init() {
        // The message prescribes `set debug 0` in a setup event plus
        // `if {$debug}`; that pair has to work too.
        assert!(!has(
            "when RULE_INIT { set debug 0 }\n\
             when HTTP_REQUEST { if {$debug} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_flag_set_in_a_later_setup_event() {
        // Handler order in the file must not decide the diagnostic.
        assert!(!has(
            "when HTTP_REQUEST { if {$debug} { log local0. hi } }\n\
             when CLIENT_ACCEPTED { set debug 0 }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_still_fires_under_a_condition_that_reads_no_flag() {
        // An ordinary conditional is not a debug gate.
        assert!(has(
            "when HTTP_REQUEST { if {[HTTP::uri] eq \"/a\"} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_still_fires_after_a_sibling_gate_closes() {
        // The gate depth must unwind: a bare `log` following a gated one is
        // still ungated.
        assert!(has(
            "when HTTP_REQUEST { if {$static::debug} { log local0. gated }\n\
             log local0. bare }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_still_fires_in_a_loop_over_a_static_list() {
        // A loop selects its body by iteration, not by a decision. The
        // `log` still runs once per request per element.
        assert!(has(
            "when HTTP_REQUEST { foreach ip $static::allowlist { log local0. $ip } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_still_fires_in_a_while_loop_on_a_static_flag() {
        assert!(has(
            "when HTTP_REQUEST { while {$static::debug} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_log_gated_inside_a_loop() {
        // The gate still reaches a body nested under a loop — the loop
        // itself is not the gate, the `if` inside it is.
        assert!(!has(
            "when HTTP_REQUEST { foreach ip $static::allowlist { \
             if {$static::debug} { log local0. $ip } } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_quiet_for_flag_set_in_a_switch_arm_of_a_setup_event() {
        // A clause list is a pattern/body sequence, not a script: read as one
        // script its patterns become command heads and the arm assignments
        // vanish, leaving the gated `log` reported.
        assert!(!has(
            "when CLIENT_ACCEPTED { switch $mode { \
             loud { set debug 1 } default { set debug 0 } } }\n\
             when HTTP_REQUEST { if {$debug} { log local0. hi } }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_still_fires_for_catch_naming_a_static_result_variable() {
        // `catch`'s body always runs, so it can never be a gate. Its other
        // arguments are variable names it writes, not a decision reading one.
        assert!(has(
            "when HTTP_REQUEST { catch { log local0. hi } static::err }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule5001_gate_does_not_leak_into_a_later_event() {
        assert!(has(
            "when CLIENT_ACCEPTED { if {$static::debug} { log local0. gated } }\n\
             when HTTP_REQUEST { log local0. bare }",
            "IRULE5001"
        ));
    }

    #[test]
    fn irule4001_fires_for_static_write_outside_rule_init() {
        assert!(has("when HTTP_REQUEST { set static::c 1 }", "IRULE4001"));
    }

    #[test]
    fn irule4001_suppressed_in_rule_init() {
        assert!(!has("when RULE_INIT { set static::c 1 }", "IRULE4001"));
    }

    #[test]
    fn irule6001_fires_for_global_qualified_write() {
        assert!(has("when HTTP_REQUEST { set ::counter 0 }", "IRULE6001"));
    }

    #[test]
    fn irule6001_fires_for_implicit_global_in_rule_init() {
        assert!(has("when RULE_INIT { set greeting hi }", "IRULE6001"));
    }

    #[test]
    fn irule6001_fires_for_global_command() {
        let cs = codes("when HTTP_REQUEST { global shared }");
        assert!(
            cs.iter()
                .any(|(c, m)| c == "IRULE6001" && m.contains("'global shared'"))
        );
    }

    fn irule6001_count(source: &str) -> usize {
        codes(source)
            .iter()
            .filter(|(c, _)| c == "IRULE6001")
            .count()
    }

    /// The writer set is the registry's `ArgRole::VarWrite` answer for the
    /// concrete call, so multi-name and switch-skipping writers — which a table
    /// of one index per command cannot express — are covered.
    #[test]
    fn irule6001_fires_for_registry_writers_the_name_table_missed() {
        for (source, expected) in [
            ("when HTTP_REQUEST { catch {HTTP::collect} ::err }", 1),
            ("when HTTP_REQUEST { lassign $l ::a ::b }", 2),
            ("when HTTP_REQUEST { regexp {(a)} $s ::m ::one }", 2),
            ("when HTTP_REQUEST { scan $s %d%d ::v ::w }", 2),
            ("when HTTP_REQUEST { binary scan $d H2 ::v }", 1),
        ] {
            assert_eq!(
                irule6001_count(source),
                expected,
                "{source} must report {expected} IRULE6001; got {:?}",
                codes(source)
            );
        }
    }

    /// `array names` declares [`ArgRole::VarRead`], not `VarWrite`, so it is not
    /// read as a write (an unconditional `"array" => Some(1)` arm would be, and
    /// would offer a code fix rewriting the *read* to `static::x`).
    #[test]
    fn irule6001_quiet_for_array_names_read() {
        assert!(!has("when HTTP_REQUEST { array names ::x }", "IRULE6001"));
        assert!(has(
            "when HTTP_REQUEST { array set ::x {a 1} }",
            "IRULE6001"
        ));
    }

    /// Every command a hand-written writer table would list still reports.
    #[test]
    fn irule6001_still_fires_for_every_name_the_old_table_listed() {
        for source in [
            "when HTTP_REQUEST { append ::c x }",
            "when HTTP_REQUEST { const ::c 1 }",
            "when HTTP_REQUEST { incr ::c }",
            "when HTTP_REQUEST { lappend ::c x }",
            "when HTTP_REQUEST { ledit ::c 0 0 x }",
            "when HTTP_REQUEST { lpop ::c }",
            "when HTTP_REQUEST { lset ::c 0 x }",
            "when HTTP_REQUEST { set ::c 0 }",
            "when HTTP_REQUEST { unset ::c }",
            "when HTTP_REQUEST { variable ::c }",
            "when HTTP_REQUEST { array set ::c {a 1} }",
            "when HTTP_REQUEST { gets $ch ::c }",
        ] {
            assert!(
                has(source, "IRULE6001"),
                "{source} must still report IRULE6001; got {:?}",
                codes(source)
            );
        }
        // `global` keeps its own message and its own branch.
        assert!(has("when HTTP_REQUEST { global shared }", "IRULE6001"));
    }

    /// The `RULE_INIT` implicit-global variant reaches the same registry
    /// writers, and its three carve-outs are registry facts:
    /// `set var` with one argument resolves as `VarRead`, and a destroyer
    /// (`unset`, `array unset`) removes a variable rather than creating an
    /// implicit global.
    #[test]
    fn irule6001_implicit_global_in_rule_init_follows_the_registry() {
        assert_eq!(irule6001_count("when RULE_INIT { lassign {1 2} a b }"), 2);
        assert!(has("when RULE_INIT { catch {foo} err }", "IRULE6001"));
        assert!(has("when RULE_INIT { set greeting hi }", "IRULE6001"));
        // `set var` (one argument) is a read.
        assert!(!has("when RULE_INIT { set greeting }", "IRULE6001"));
        // Destroyers create nothing.
        assert!(!has("when RULE_INIT { unset foo }", "IRULE6001"));
        assert!(!has("when RULE_INIT { array unset foo }", "IRULE6001"));
        // `array names` is a read here too.
        assert!(!has("when RULE_INIT { array names foo }", "IRULE6001"));
        // A `static::` target is already per-TMM.
        assert!(!has("when RULE_INIT { set static::c 1 }", "IRULE6001"));
    }

    /// The seven-row dynamic-code table of measurements §4c: the rule
    /// compiler's load-time bans scan **braced script literals** — wrapping
    /// `proc` in `eval {…}` / `uplevel #0 {…}` changes nothing, and nesting
    /// is not an escape hatch — while `eval`/`uplevel` themselves are fine,
    /// a literal call head still fails load-time resolution (§4a), and
    /// script text held in a variable escapes the scan entirely, widening
    /// the realm state instead (a runtime-defined proc is a persistent
    /// per-TMM global surviving across events and connections).
    #[test]
    fn the_measurements_4c_seven_row_dynamic_code_table() {
        // Row 1: bare `proc` in a `when` body — REJECT.
        assert!(has(
            "when RULE_INIT { proc p {} { return 1 } }",
            "IRULE5006"
        ));
        // Rows 2-3: braced `eval` / `uplevel` wrappers — REJECT with the
        // same diagnostic as the bare form (the scan is lexical). Any
        // level spelling; nesting is not an escape hatch.
        for src in [
            "when RULE_INIT { eval {proc p {} { return 1 }} }",
            "when RULE_INIT { uplevel #0 {proc p {} { return 1 }} }",
            "when RULE_INIT { uplevel {proc p {} { return 1 }} }",
            "when RULE_INIT { uplevel 1 {proc p {} { return 1 }} }",
            "when RULE_INIT { eval {eval {proc p {} { return 1 }}} }",
        ] {
            assert!(has(src, "IRULE5006"), "{src}: §4c braced-literal scan");
        }
        // Rows 4-5: `eval` / `uplevel` of a harmless braced literal —
        // ACCEPT (`eval` itself is fine; the ban is on `proc`).
        assert!(!has(
            "when RULE_INIT { eval {set static::x 1} }",
            "IRULE5006"
        ));
        assert!(!has(
            "when RULE_INIT { uplevel #0 {set static::x 1} }",
            "IRULE5006"
        ));
        // Row 6: top-level `proc` + literal call head — REJECT (§4a
        // load-time resolution: a rule proc is reachable only via `call`).
        assert!(has(
            "proc p {} { return 1 }\nwhen RULE_INIT { p }",
            "IRULE5005"
        ));
        assert!(!has(
            "proc p {} { return 1 }\nwhen RULE_INIT { call p }",
            "IRULE5005"
        ));
        // Row 7: variable-held define + call — ACCEPT, with the May
        // widening: the hidden script may define procs (persistent
        // per-TMM globals, §4c), so the realm state records a dynamic
        // provider and literal-surface checks abstain.
        let hidden = "when RULE_INIT { set s \"proc dpp {} { return persisted }\"\n  \
                      uplevel #0 $s\n  set c \"dpp\"\n  uplevel #0 $c }";
        let mut analyser = Analyser::new();
        let res = analyser.analyse(hidden, "f5-irules");
        assert!(
            res.has_dynamic_providers,
            "a dynamic uplevel at event scope must widen the realm state"
        );
        assert!(
            !res.diagnostics
                .iter()
                .any(|d| matches!(d.code.as_str(), "IRULE5005" | "IRULE5006" | "W123")),
            "the hidden define+call form is accepted: {:?}",
            res.diagnostics
        );
        // Control: a braced-literal eval body does NOT widen the realm.
        let mut analyser = Analyser::new();
        let res = analyser.analyse("when RULE_INIT { eval {set static::x 1} }", "f5-irules");
        assert!(!res.has_dynamic_providers);
    }

    #[test]
    fn irule5006_fires_for_proc_in_nested_body() {
        assert!(has(
            "when HTTP_REQUEST { proc helper {} { return 1 } }",
            "IRULE5006"
        ));
    }

    #[test]
    fn irule5006_quiet_for_top_level_proc() {
        assert!(!has("proc helper {} { return 1 }", "IRULE5006"));
    }

    #[test]
    fn irule5007_fires_for_event_command_at_top_level() {
        assert!(has("HTTP::respond 200", "IRULE5007"));
    }

    #[test]
    fn irule5007_quiet_inside_when_block() {
        assert!(!has("when HTTP_REQUEST { HTTP::respond 200 }", "IRULE5007"));
    }

    #[test]
    fn irule5007_rejects_every_executable_top_level_form() {
        for source in ["set x 1", "puts hello", "call helper", "helper"] {
            assert!(has(source, "IRULE5007"), "missing IRULE5007 for {source:?}");
        }
    }

    #[test]
    fn irule5007_accepts_exactly_the_registry_declaration_surface() {
        for source in [
            "when RULE_INIT {}",
            "proc helper {} {}",
            "timing on",
            "priority 100",
        ] {
            assert!(
                !has(source, "IRULE5007"),
                "unexpected IRULE5007 for {source:?}"
            );
        }
    }

    #[test]
    fn irule4003_fires_for_cross_event_variable() {
        let src = "when HTTP_REQUEST { set token abc }\nwhen CLIENT_DATA { log local0. $token }";
        assert!(has(src, "IRULE4003"));
    }

    #[test]
    fn irule4003_quiet_for_commented_out_second_event() {
        // The "other event" exists only in a comment, so there is no second
        // handler and no cross-event concern.  A byte scan would read the
        // comment as a `when` block and invent the hint.
        let src = "when HTTP_REQUEST { set token abc }\n# when CLIENT_DATA { log local0. $token }";
        assert!(!has(src, "IRULE4003"));
    }

    #[test]
    fn irule4003_quiet_for_second_event_inside_a_string_literal() {
        let src = "when HTTP_REQUEST { set token abc }\n\
                   log local0. \"when CLIENT_DATA { log local0. $token }\"";
        assert!(!has(src, "IRULE4003"));
    }

    #[test]
    fn irule5003_fires_for_ne_zero_decrement_loop() {
        assert!(has(
            "when HTTP_REQUEST { while {$count != 0} { incr count -1 } }",
            "IRULE5003"
        ));
    }

    #[test]
    fn irule5003_fires_for_zero_ne_braced_form() {
        assert!(has(
            "when HTTP_REQUEST { while {0 ne ${n}} { incr n -2 } }",
            "IRULE5003"
        ));
    }

    #[test]
    fn irule5003_quiet_for_greater_than_zero() {
        assert!(!has(
            "when HTTP_REQUEST { while {$x > 0} { incr x -1 } }",
            "IRULE5003"
        ));
    }

    #[test]
    fn irule5003_quiet_when_body_decrements_other_var() {
        assert!(!has(
            "when HTTP_REQUEST { while {$count != 0} { incr other -1 } }",
            "IRULE5003"
        ));
    }

    /// IRULE5003 takes the loop whose iteration plan is a bare condition, and
    /// a decrement the registry's integer cell update states at any depth of
    /// its body: the text `incr count -1` as a `log` argument is data, which
    /// the substring scan read as a decrement.
    #[test]
    fn irule5003_reads_the_plan_and_the_cell_update() {
        assert!(has(
            "when HTTP_REQUEST { while {$count != 0} { if {1} { incr count -1 } } }",
            "IRULE5003"
        ));
        assert!(has(
            "when HTTP_REQUEST { while {$count != 0} { ::incr count -3 } }",
            "IRULE5003"
        ));
        assert!(!has(
            "when HTTP_REQUEST { while {$count != 0} { log local0. \"incr count -1\"; set count 0 } }",
            "IRULE5003"
        ));
        assert!(!has(
            "when HTTP_REQUEST { while {$count != 0} { incr count } }",
            "IRULE5003"
        ));
    }

    #[test]
    fn find_loop_ne_zero_handles_both_orders() {
        let config = tcl_lexer::LexerConfig::default();
        assert_eq!(
            find_loop_ne_zero("$count != 0", config).as_deref(),
            Some("count")
        );
        assert_eq!(find_loop_ne_zero("0 ne ${n}", config).as_deref(), Some("n"));
        assert_eq!(find_loop_ne_zero("$x > 0", config), None);
    }

    #[test]
    fn no_irule_checks_outside_f5_dialect() {
        let mut a = Analyser::new();
        let res = a.analyse("when AUTH_SUCCESS { set static::c 1 }", "tcl");
        assert!(
            !res.diagnostics
                .iter()
                .any(|d| d.code.as_str().starts_with("IRULE"))
        );
    }

    #[test]
    fn collect_event_bodies_extracts_priority_form() {
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let blocks = super::collect_event_bodies(
            "when HTTP_REQUEST priority 5 { body1 }",
            Some(registry),
            &crate::realm::CommandBindingRealm::default(),
        );
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].0, "HTTP_REQUEST");
        assert_eq!(blocks[0].1[0].trim(), "body1");
    }

    #[test]
    fn collect_event_bodies_ignores_comments_and_string_literals() {
        // Neither a commented-out handler nor one quoted inside a string is a
        // command, so neither contributes an event body; a byte scan would
        // invent both.
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let source = "# when HTTP_REQUEST { log local0. $x }\n\
                      log local0. \"when LB_SELECTED { set y 1 }\"\n\
                      when CLIENT_ACCEPTED { set z 1 }\n";
        let blocks = super::collect_event_bodies(
            source,
            Some(registry),
            &crate::realm::CommandBindingRealm::default(),
        );
        let names: Vec<&str> = blocks.iter().map(|(e, _)| e.as_str()).collect();
        assert_eq!(names, vec!["CLIENT_ACCEPTED"]);
    }

    /// TMM accepts a handler written with no separator before its body —
    /// `when {HTTP_REQUEST}{ … }` — because the `}{` sequence acts as a
    /// command-word separator in the iRules grammar.  The collector must
    /// segment with the *document's* dialect config to see it: segmenting with
    /// `LexerConfig::default()` reads the whole line as one malformed word,
    /// finds no event handler, and silently drops every handler written that
    /// way from IRULE4003's index.
    #[test]
    fn collect_event_bodies_honours_the_tmm_ghost_separator() {
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let source = "when {HTTP_REQUEST}{ set token abc }\n\
                      when {CLIENT_DATA}{ log local0. $token }\n";
        let blocks = super::collect_event_bodies(
            source,
            Some(registry),
            &crate::realm::CommandBindingRealm::default(),
        );
        let names: Vec<&str> = blocks.iter().map(|(e, _)| e.as_str()).collect();
        assert_eq!(names, vec!["HTTP_REQUEST", "CLIENT_DATA"]);
    }

    #[test]
    fn irule4003_fires_across_ghost_separated_events() {
        let src = "when {HTTP_REQUEST}{ set token abc }\n\
                   when {CLIENT_DATA}{ log local0. $token }";
        assert!(
            has(src, "IRULE4003"),
            "the `}}{{` ghost separator must not hide the second handler; got {:?}",
            codes(src)
        );
    }

    #[test]
    fn irule4003_fires_across_spaced_events_the_same_way() {
        // Control: the spaced spelling of the same two handlers, which the
        // default-config segmentation already saw.
        let src = "when {HTTP_REQUEST} { set token abc }\n\
                   when {CLIENT_DATA} { log local0. $token }";
        assert!(
            has(src, "IRULE4003"),
            "the spaced spelling must keep reporting; got {:?}",
            codes(src)
        );
    }

    #[test]
    fn irule4003_ignores_invalid_nested_event_handler() {
        let src = "when HTTP_REQUEST {\n\
                       set token abc\n\
                       if {1} { when CLIENT_DATA { log local0. $token } }\n\
                   }";
        assert!(has(src, "IRULE5006"), "nested when must be rejected");
        assert!(
            !has(src, "IRULE4003"),
            "an invalid nested when must not manufacture a second event inventory"
        );
    }

    #[test]
    fn nested_event_handler_retains_outer_event_context() {
        let src = "when HTTP_REQUEST { when CLIENT_ACCEPTED { HTTP::respond 200 } }";
        assert!(has(src, "IRULE5006"), "nested when must be rejected");
        assert!(
            irule1001(src).is_empty(),
            "the invalid nested body remains in HTTP_REQUEST context"
        );
    }

    #[test]
    fn event_handler_inside_proc_does_not_manufacture_event_context() {
        let src = "proc target {} { return 1 }\n\
                   proc helper {} { when HTTP_REQUEST { target } }";
        assert!(has(src, "IRULE5006"), "when inside proc must be rejected");
        assert!(
            !has(src, "IRULE5005"),
            "an invalid nested handler is inert, so its data must not be \
             diagnosed as an executable direct proc dispatch"
        );
    }

    #[test]
    fn var_referenced_in_matches_both_forms() {
        let config = tcl_lexer::LexerConfig::default();
        assert!(var_referenced_in("x", "log local0. $x", config));
        assert!(var_referenced_in("x", "log local0. ${x}", config));
        assert!(!var_referenced_in("x", "log local0. $xyz", config));
        assert!(!var_referenced_in("x", "no dollar here", config));
    }

    /// Tcl 8.4.20 through 9.1.0 read `$x::y` as the one name `x::y` and
    /// `$x:y` as `x` then text `:y`.
    #[test]
    fn var_referenced_in_ends_names_by_the_lexer() {
        let config = tcl_lexer::LexerConfig::default();
        assert!(!var_referenced_in("x", "log local0. $x::y", config));
        assert!(var_referenced_in("x::y", "log local0. $x::y", config));
        assert!(var_referenced_in("x", "log local0. $x:y", config));
        assert!(var_referenced_in("k", "log local0. $a($k)", config));
    }

    /// `$a::b` names `a::b` in every release (8.4.20–9.1.0), which is not a
    /// word-character name, and `$a(i)` is an array element, not a scalar.
    #[test]
    fn find_loop_ne_zero_rejects_qualified_and_element_reads() {
        let config = tcl_lexer::LexerConfig::default();
        assert_eq!(find_loop_ne_zero("$a::b != 0", config), None);
        assert_eq!(find_loop_ne_zero("$a(i) != 0", config), None);
        assert_eq!(find_loop_ne_zero("0 != $a::b", config), None);
    }

    // IRULE1001 — command-event-validity.  Messages and severities below are
    // pinned against the command-event-validity checker (run on the same
    // snippets) and the registry legality matrix.

    /// `(severity, message)` for every IRULE1001 diagnostic, whole-file.
    fn irule1001(source: &str) -> Vec<(Severity, String)> {
        irule1001_for(source, None)
    }

    fn irule1001_for(source: &str, bigip_version: Option<&str>) -> Vec<(Severity, String)> {
        let mut a = Analyser::new().with_bigip_version(bigip_version.map(str::to_owned));
        a.analyse(source, "f5-irules")
            .diagnostics
            .into_iter()
            .filter(|d| d.code == DiagCode::Irule1001)
            .map(|d| (d.severity, d.message))
            .collect()
    }

    #[test]
    fn irule1001_quiet_for_legal_command_with_inferred_profile() {
        // HTTP_REQUEST infers the HTTP profile, so HTTP::respond is fully
        // satisfied — no diagnostic at all.
        assert!(irule1001("when HTTP_REQUEST { HTTP::respond 200 content \"ok\" }").is_empty());
    }

    #[test]
    fn irule1001_warns_command_unmet_requirements() {
        // HTTP::respond in CLIENT_ACCEPTED: the L4 event provides no HTTP
        // profile, so it "may not work" with the missing-requirement reason.
        let diags = irule1001("when CLIENT_ACCEPTED { HTTP::respond 200 content \"ok\" }");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].0, Severity::Warning);
        assert_eq!(
            diags[0].1,
            "'HTTP::respond' may not work in CLIENT_ACCEPTED: requires profile FASTHTTP or HTTP."
        );
    }

    #[test]
    fn irule1001_hints_unconfirmed_namespace_profile() {
        // SSL::cipher is legal in HTTP_REQUEST but assumes an SSL profile the
        // file doesn't confirm — an informational hint, OR-listed + sorted.
        let diags = irule1001("when HTTP_REQUEST { SSL::cipher name }");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].0, Severity::Hint);
        assert_eq!(
            diags[0].1,
            "'SSL::cipher' assumes profile CLIENTSSL or PERSIST or SERVERSSL or \
             SSL_PERSISTENCE on the virtual server."
        );
    }

    /// The two cells the appliance measurements single out as *"exactly
    /// the mistakes an editor should catch"*
    /// (`docs/design/f5/bigip-irule-parser-measurements.md` §8): the rule
    /// compiler refuses `HTTP::uri` in `HTTP_RESPONSE` and `HTTP::status`
    /// in `HTTP_REQUEST` at rule load, though both events carry an HTTP
    /// profile. The registry model must refuse them too — the F5 conformance
    /// corpus (`tcl_registry::f5::corpus`) carries both rows as `Agrees`.
    #[test]
    fn irule1001_warns_the_measured_http_asymmetries() {
        for (source, command, event) in [
            (
                "when HTTP_RESPONSE { HTTP::uri }",
                "HTTP::uri",
                "HTTP_RESPONSE",
            ),
            (
                "when HTTP_REQUEST { HTTP::status }",
                "HTTP::status",
                "HTTP_REQUEST",
            ),
        ] {
            let diags = irule1001(source);
            assert_eq!(diags.len(), 1, "{source}");
            assert_eq!(diags[0].0, Severity::Warning, "{source}");
            assert!(
                diags[0]
                    .1
                    .starts_with(&format!("'{command}' cannot be used in {event}.")),
                "{}",
                diags[0].1
            );
        }
    }

    /// The mirror image, and the reason the rule cannot be a blanket
    /// tightening: the same §8 sweep measured `IP::server_addr` accepted
    /// in every traffic event including the client-side ones (its own
    /// documentation says it returns `0` before the serverside connection
    /// exists), and `HTTP::uri`/`HTTP::status`/`HTTP::collect` accepted in
    /// `LB_SELECTED`, which implies no HTTP profile at all. Warning on any of
    /// these is a false positive.
    #[test]
    fn irule1001_quiet_for_the_measured_acceptances() {
        // `IP::server_addr` has no profile requirement at all, so these
        // are silent outright.
        for source in [
            "when CLIENT_ACCEPTED { IP::server_addr }",
            "when CLIENT_DATA { IP::server_addr }",
            "when HTTP_REQUEST { IP::server_addr }",
            "when CLIENT_CLOSED { IP::server_addr }",
        ] {
            assert!(
                irule1001(source).is_empty(),
                "{source}: {:?}",
                irule1001(source)
            );
        }
        // The `HTTP::*` trio in `LB_SELECTED` keeps the *informational*
        // half: the event implies no HTTP profile, so the file cannot
        // confirm the virtual server carries one, and the unconfirmed
        // -namespace-profile hint still fires. What must be gone is the
        // **warning** — the appliance loads all three there (§8), so claiming
        // otherwise would be a false positive.
        for source in [
            "when LB_SELECTED { HTTP::uri }",
            "when LB_SELECTED { HTTP::status }",
            "when LB_SELECTED { HTTP::collect }",
        ] {
            let diags = irule1001(source);
            assert!(
                diags
                    .iter()
                    .all(|(severity, _)| *severity == Severity::Hint),
                "{source}: {diags:?}"
            );
            assert!(
                diags
                    .iter()
                    .all(|(_, message)| message.contains("assumes profile")),
                "{source}: {diags:?}"
            );
        }
    }

    /// `SSL::cipher` is refused either side of a completed handshake and
    /// in `RULE_INIT`, and accepted in the three events between (§8) — the
    /// registry model follows the measured row rather than accepting it
    /// everywhere.
    #[test]
    fn irule1001_follows_the_measured_ssl_cipher_row() {
        // The four handshake-adjacent events are a measured closed list,
        // so they read as an exclusion…
        for event in [
            "CLIENT_ACCEPTED",
            "CLIENT_DATA",
            "SERVER_CONNECTED",
            "CLIENT_CLOSED",
        ] {
            let source = format!("when {event} {{ SSL::cipher name }}");
            let diags = irule1001(&source);
            assert_eq!(diags.len(), 1, "{source}");
            assert_eq!(diags[0].0, Severity::Warning, "{source}");
            assert!(
                diags[0]
                    .1
                    .starts_with(&format!("'SSL::cipher' cannot be used in {event}.")),
                "{}",
                diags[0].1
            );
        }
        // …while `RULE_INIT` is refused for the ordinary reason, with the
        // reason spelled out. `LB::server` differs from `SSL::cipher` in
        // exactly one cell: that is the only one it is refused in.
        for command in ["SSL::cipher name", "LB::server pool"] {
            let source = format!("when RULE_INIT {{ {command} }}");
            let diags = irule1001(&source);
            assert_eq!(diags.len(), 1, "{source}");
            assert_eq!(diags[0].0, Severity::Warning, "{source}");
            assert!(
                diags[0]
                    .1
                    .contains("may not work in RULE_INIT: no active traffic flow"),
                "{}",
                diags[0].1
            );
        }
        assert!(irule1001("when CLIENT_ACCEPTED { LB::server pool }").is_empty());
    }

    #[test]
    fn irule1001_warns_excluded_event_with_available_list() {
        // HA::status is excluded from RULE_INIT; the "Available in: …" list is
        // the first five (sorted) legal events plus a "(+N more)" tail.
        let diags = irule1001("when RULE_INIT { HA::status }");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].0, Severity::Warning);
        assert!(
            diags[0]
                .1
                .starts_with("'HA::status' cannot be used in RULE_INIT. Available in: "),
            "{}",
            diags[0].1
        );
        assert!(diags[0].1.contains("(+") && diags[0].1.ends_with("more)."));
    }

    /// STATE-7 observations describe measured runtime failures separately
    /// from load acceptance, and apply only when the document pins the exact
    /// measured release. Forms outside the measurement retain legacy checks.
    #[test]
    fn irule1001_state7_observation_is_exact_release_and_form_pinned() {
        for (command, load_result) in [
            (
                "HTTP::uri",
                "with mcpd warning 'command is not valid in RULE_INIT (RULE_INIT)'",
            ),
            (
                "HTTP::status",
                "with mcpd warning 'command is not valid in RULE_INIT (RULE_INIT)'",
            ),
            (
                "HTTP::respond 200 content {lab}",
                "with mcpd warning 'command is not valid in RULE_INIT (RULE_INIT)'",
            ),
            (
                "HTTP::collect 4",
                "with mcpd warning 'command is not valid in RULE_INIT (RULE_INIT)'",
            ),
            ("TCP::collect 4", "without an mcpd warning"),
            ("TCP::payload", "without an mcpd warning"),
        ] {
            let source = format!("when RULE_INIT {{ {command} }}");
            let pinned = irule1001_for(&source, Some("21.1.0.1"));
            assert_eq!(pinned.len(), 1, "{source}: {pinned:?}");
            assert_eq!(pinned[0].0, Severity::Warning, "{source}");
            assert!(
                pinned[0].1.contains(load_result),
                "{source}: {}",
                pinned[0].1
            );
            assert!(
                pinned[0].1.contains("fails in RULE_INIT at runtime"),
                "{source}: {}",
                pinned[0].1
            );
            assert!(
                irule1001_for(&source, None)
                    .iter()
                    .all(|(_, message)| !message.contains("fails in RULE_INIT at runtime")),
                "un-pinned {source} inherited exact-release evidence"
            );
            assert!(
                irule1001_for(&source, Some("14.1.0"))
                    .iter()
                    .all(|(_, message)| !message.contains("fails in RULE_INIT at runtime")),
                "other release {source} inherited exact-release evidence"
            );
        }

        for version in [None, Some("21.1.0.1"), Some("14.1.0")] {
            assert!(
                irule1001_for("when RULE_INIT { set x 1; set x }", version).is_empty(),
                "full stock set control at {version:?}"
            );
        }

        // The recorded HTTP::respond row is only for a literal braced body.
        let different_body = "when RULE_INIT { HTTP::respond 200 content other }";
        assert!(
            irule1001_for(different_body, Some("21.1.0.1"))
                .iter()
                .all(|(_, message)| !message.contains("fails in RULE_INIT at runtime")),
            "an unmeasured HTTP::respond form inherited the observation"
        );
    }

    #[test]
    fn irule1001_hint_suppressed_by_profile_directive() {
        // A leading `# profiles: CLIENTSSL` directive confirms the SSL stack,
        // so SSL::cipher's profile hint is suppressed.
        assert!(
            irule1001("# profiles: CLIENTSSL\nwhen HTTP_REQUEST { SSL::cipher name }").is_empty()
        );
    }

    #[test]
    fn irule1001_hint_suppressed_by_inferred_event_profile() {
        // A CLIENTSSL_HANDSHAKE handler in the file infers CLIENTSSL, which
        // covers SSL::cipher's requirement — hint suppressed.
        let src =
            "when CLIENTSSL_HANDSHAKE { log local0. hi }\nwhen HTTP_REQUEST { SSL::cipher name }";
        assert!(irule1001(src).is_empty());
    }

    #[test]
    fn irule1001_fp_map_configuration_is_not_limited_to_fix_message() {
        // FP: `FIX::tag map set` is configuration. F5 documents it as valid
        // in any event, unlike `FIX::tag get`; the form distinction is in the
        // registry, not this checker.
        assert!(irule1001("when RULE_INIT { FIX::tag map set client_1 tag_map }").is_empty());
    }

    #[test]
    fn irule1001_tp_fix_message_read_rejects_an_unrelated_event() {
        // TP: the live-message read form has a deliberately closed event
        // surface. This also pins the generic `only_in` diagnostic wording.
        assert_eq!(
            irule1001("when RULE_INIT { FIX::tag get 49 }"),
            vec![(
                (Severity::Warning),
                "'FIX::tag' cannot be used in RULE_INIT. Available in: FIX_MESSAGE.".to_string()
            )]
        );
    }

    #[test]
    fn irule1001_tn_fix_message_read_is_accepted_in_its_documented_event() {
        // TN: the same `get` form is legal at FIX_MESSAGE, whose event data
        // supplies the required FIX profile.
        assert!(irule1001("when FIX_MESSAGE { FIX::tag get 49 }").is_empty());
    }

    #[test]
    fn irule1001_mqtt_payload_forms_follow_registry_event_contracts() {
        // The current-message forms are available at ingress, while a bare
        // collected-payload read is limited to the corresponding DATA event.
        for form in ["length", "replace bytes", "prepend bytes"] {
            assert!(
                irule1001(&format!(
                    "when MQTT_CLIENT_INGRESS {{ MQTT::payload {form} }}"
                ))
                .is_empty(),
                "MQTT::payload {form} must be valid at ingress"
            );
        }
        assert_eq!(
            irule1001("when MQTT_CLIENT_INGRESS { set bytes [MQTT::payload] }"),
            vec![(
                Severity::Warning,
                "'MQTT::payload' cannot be used in MQTT_CLIENT_INGRESS. Available in: MQTT_CLIENT_DATA, MQTT_SERVER_DATA."
                    .to_string(),
            )]
        );
        assert!(
            irule1001("when MQTT_CLIENT_DATA { set bytes [MQTT::payload] }").is_empty(),
            "the bare collected-payload form is valid in MQTT_CLIENT_DATA"
        );
        assert!(
            irule1001("when MQTT_CLIENT_INGRESS { MQTT::payload $form bytes }").is_empty(),
            "a dynamic form must fall back to the profile requirement"
        );
    }

    #[test]
    fn irule1001_fn_prevention_documented_examples_are_not_invalidated() {
        // Treating optional protocol consumers as mandatory requirements draws
        // false warnings here. The generic event-contract test covers every
        // registry example; these two data rows are kept as focused cases.
        assert!(irule1001("when HTTP_REQUEST { active_members web_pool }").is_empty());
        assert!(irule1001("when HTTP_REQUEST { snat automap }").is_empty());
    }

    #[test]
    fn irule5007_rejects_all_executable_forms_at_top_level() {
        // Form resolution may refine an executable command's event contract,
        // but it cannot turn that command into a top-level declaration.
        assert!(has("FIX::tag map set client_1 tag_map", "IRULE5007"));
        assert!(has("FIX::tag get 49", "IRULE5007"));
    }

    #[test]
    fn irule1001_quiet_at_top_level_without_event() {
        // No enclosing `when` block ⇒ no event context ⇒ the check never runs.
        assert!(irule1001("HTTP::respond 200").is_empty());
    }

    #[test]
    fn irule1001_quiet_outside_f5_dialect() {
        let mut a = Analyser::new();
        let res = a.analyse("when CLIENT_ACCEPTED { HTTP::respond 200 }", "tcl");
        assert!(
            !res.diagnostics
                .iter()
                .any(|d| d.code == DiagCode::Irule1001)
        );
    }

    #[test]
    fn profile_info_description_or_lists_sorted_unconfirmed() {
        let profiles = profile_registry();
        // No requirement → None.
        assert_eq!(profile_info_description(&[], &[], profiles), None);
        // Confirmed by file → None.
        assert_eq!(
            profile_info_description(&["HTTP"], &["HTTP"], profiles),
            None
        );
        // Unconfirmed → sorted OR-list.
        assert_eq!(
            profile_info_description(&["HTTP", "FASTHTTP"], &[], profiles).as_deref(),
            Some("assumes profile FASTHTTP or HTTP on the virtual server")
        );
    }

    #[test]
    fn missing_requirements_description_reports_the_unmet_stack_requirements() {
        let profiles = profile_registry();
        let events = event_registry();
        let server_req = EventRequires {
            client_side: false,
            server_side: true,
            transport: None,
            profiles: &[],
            also_in: &[],
            flow: false,
        };
        let props = events.get_props("CLIENT_ACCEPTED").expect("known event");
        assert_eq!(
            missing_requirements_description(props, &server_req, profiles),
            "no server-side connection"
        );
    }
}
