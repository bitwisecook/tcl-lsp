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
//! - **IRULE1009** (WARNING): invalid event-handler priority.
//! - **IRULE2003** (ERROR): unsafe iRules command (context escalation).
//! - **IRULE3102** (WARNING): `HTTP::path`/`uri`/`query` getter without `-normalized`.
//! - **IRULE2101** (HINT): heavy `regexp` in a hot event.
//! - **IRULE4001** (WARNING): write to `static::` outside `RULE_INIT`.
//! - **IRULE4003** (HINT): variable scoping concern across events.
//! - **IRULE5001** (HINT): ungated `log` in a high-frequency event.
//! - **IRULE5003** (HINT): `while {$v != 0}` decrement loop can miss zero.
//! - **IRULE5006** (WARNING): top-level-only command in a nested body.
//! - **IRULE5007** (WARNING): event-context command used at top level.
//! - **IRULE6001** (WARNING): global namespace variable usage.

use std::sync::OnceLock;
use tcl_core_types::DiagCode;
use tcl_registry::facts::FactView;

use tcl_lexer::{Token, TokenType};
use tcl_registry::events::{EventProps, EventRegistry, EventRequires};
use tcl_registry::profiles::ProfileRegistry;
use tcl_registry::{ArgRole, Traits};

use tcl_core_types::Severity;
use tcl_diagnostics::rules::SiteContext;
use tcl_model::diagnostic::{Diagnostic, Producer};

/// Process-wide cached iRules event registry.  The data is static, so
/// building it once and sharing it avoids rebuilding the table on every
/// command (`EventRegistry::build` walks the whole event-props table).
fn event_registry() -> &'static EventRegistry {
    static REGISTRY: OnceLock<EventRegistry> = OnceLock::new();
    REGISTRY.get_or_init(EventRegistry::build)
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

fn is_hot_event(event: &str) -> bool {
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

struct FileProfiles(Vec<String>);
struct DebugFlags((Vec<tcl_unit::connection_scope::EventCell>, bool));

struct EventCheck<'a, 'site> {
    site: &'a SiteContext<'site>,
    out: &'a mut Vec<Diagnostic>,
}

pub(super) fn check(site: &SiteContext<'_>, out: &mut Vec<Diagnostic>) {
    let SiteContext {
        command,
        args,
        tokens,
        command_token,
        ..
    } = *site;
    let mut check = EventCheck { site, out };
    let event = site
        .enclosing
        .map(tcl_model::host_event::HostEventContext::event);
    if let Some(event) = event {
        check.emit_irule1001_command_event_validity(command, args, command_token, event);
    }
    check.emit_irules_handler_diagnostics(command, args, tokens, site.single, command_token);
    check.emit_irule2003_unsafe_command(command, command_token);
    check.emit_irule3102_unnormalised_getter();
    check.emit_irule2101_heavy_regex(command, command_token, event);
    check.emit_irule5001_ungated_log(command, command_token, event);
    let context = execution_context(site);
    check.emit_irule5006_top_level_only(command, command_token, context);
    check.emit_irule5007_top_level_executable(command, command_token, context);
    check.emit_irule5003_loop_bound_inequality(command, args, tokens);
}

fn execution_context(site: &SiteContext<'_>) -> tcl_registry::events::IrulesExecutionContext {
    use tcl_registry::events::IrulesExecutionContext;
    if site.enclosing.is_some() {
        IrulesExecutionContext::EventBody
    } else if site.in_procedure {
        IrulesExecutionContext::ProcedureBody
    } else if site.body_depth == 0 {
        IrulesExecutionContext::TopLevel
    } else {
        IrulesExecutionContext::InvalidNestedBody
    }
}

impl EventCheck<'_, '_> {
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
        cmd_tok: Token,
        event: &str,
    ) {
        let registry = self.site.registry;
        let Some(spec) = tcl_registry::model::ingress::irules_context()
            .context()
            .resolve_spec(registry, cmd_name)
        else {
            return;
        };
        let events = event_registry();
        let profiles = profile_registry();
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let requirements = spec.event_requirements_for_args(&arg_refs);

        if registry.is_irules_call_legal_in_event(cmd_name, &arg_refs, event, events, profiles) {
            // Legal — only an informational profile hint may fire.  Namespace
            // profiles (`HTTP::respond` ⇒ HTTP) take precedence over the
            // command's own `event_requires.profiles`.
            let profiles_in_source = self.site.whole_document.then(|| {
                self.site.memo(|| {
                    FileProfiles(
                        tcl_registry::profiles::compute_file_profiles_with_registry_and_head_resolver(
                            self.site.source,
                            events,
                            profiles,
                            self.site.generation.commands(),
                            self.site.bindings,
                        ),
                    )
                })
            });
            let file_profiles: Vec<&str> = profiles_in_source
                .as_deref()
                .into_iter()
                .flat_map(|profiles| profiles.0.iter().map(String::as_str))
                .collect();
            let hint = (!requirements.matched_form)
                .then(|| {
                    profiles.namespace_for_command_spec(spec).and_then(|ns| {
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
                self.out.push(Diagnostic::new(
                    Producer::Analyser,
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
            self.out.push(Diagnostic::new(
                Producer::Analyser,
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
            self.out.push(Diagnostic::new(
                Producer::Analyser,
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
            self.out.push(Diagnostic::new(
                Producer::Analyser,
                DiagCode::Irule1001,
                cmd_tok.span,
                message,
                Severity::Warning,
            ));
        }
    }

    /// **IRULE5003.** `while {$var != 0} { incr var -1 }` can miss zero.
    ///
    /// The loop is the one whose iteration plan is a bare condition, read
    /// with its body off the plan's words
    /// ([`tcl_analysis::value_transfer::resolved_iteration_plan`]); the body
    /// decrements the variable when a cell update the registry declares an
    /// integer increment of it adds a negative amount. An analyse with no
    /// registry reads the catalogue's, as the loop checks do.
    fn emit_irule5003_loop_bound_inequality(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        let generation = self.site.generation;
        let registry = generation.commands().facts();
        let Some(spec) = generation.context().resolve_spec(registry, cmd_name) else {
            return;
        };
        let head = spec.descriptor_key().label();
        let Some(plan) =
            tcl_analysis::value_transfer::resolved_iteration_plan(registry, head, args)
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
        let Some(var_name) = find_loop_ne_zero(condition) else {
            return;
        };
        if !tcl_diagnostics::analyser::bounds_checks::body_decrements(
            body,
            &var_name,
            self.site.generation,
            self.site.lexer_config,
        ) {
            return;
        }
        self.out.push(Diagnostic::new(
            Producer::Analyser,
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
        let misplaced = self
            .site
            .registry
            .irules_command_placement(cmd_name, context)
            == tcl_registry::events::IrulesCommandPlacement::RequiresTopLevel;
        if !misplaced {
            return;
        }
        self.out.push(Diagnostic::new(
            Producer::Analyser,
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
        let registry = self.site.registry;
        if registry.irules_command_placement(cmd_name, context)
            != tcl_registry::events::IrulesCommandPlacement::RequiresEventOrProcedure
        {
            return;
        }
        self.out.push(Diagnostic::new(Producer::Analyser,
    DiagCode::Irule5007,
    cmd_tok.span,
    format!(
                "'{cmd_name}' is executable and cannot appear at iRules top level — use it inside a `when` block or a top-level `proc`."
            ),
    Severity::Warning,
));
    }

    /// Validate the written event handler through the shared declaration reader.
    fn emit_irules_handler_diagnostics(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
    ) {
        if self.site.body_depth != 0 {
            return;
        }
        let registry = self.site.registry;
        let Some(policy) = registry.event_handler_priority(cmd_name) else {
            return;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(closed) = tcl_registry::events::closed_braced_argument_words(
            self.site.source,
            arg_tokens,
            arg_single,
        ) else {
            return;
        };
        let Some(arguments) = tcl_registry::events::IrulesDeclarationArguments::new(
            &words, arg_tokens, arg_single, &closed,
        ) else {
            return;
        };
        match registry.read_irules_event_declaration(arguments) {
            Some(Ok(tcl_registry::events::IrulesTopLevelDeclaration::Event {
                priority, ..
            })) => {
                let tok = arg_tokens[0];
                if arg_single[0] && matches!(tok.kind, TokenType::Esc | TokenType::Str) {
                    self.emit_irule1002_unknown_event(&args[0], tok);
                    self.emit_irule1003_deprecated_event(&args[0], tok);
                }
                if priority.is_none() && policy.warn_when_implicit {
                    self.emit_irule1004_missing_priority(cmd_name, cmd_tok, policy.keyword);
                }
            }
            Some(Err(index))
                if arg_single[index]
                    && matches!(arg_tokens[index].kind, TokenType::Esc | TokenType::Str) =>
            {
                self.out.push(Diagnostic::new(
                    Producer::Analyser,
                    DiagCode::Irule1009,
                    arg_tokens[index].span,
                    format!(
                        "Event priority must be an integer from {} to {}.",
                        policy.min_priority, policy.max_priority,
                    ),
                    Severity::Warning,
                ));
            }
            _ => {}
        }
    }

    /// **IRULE1002.** A literal event name is unknown or unavailable at the target release.
    fn emit_irule1002_unknown_event(&mut self, event_name: &str, tok: Token) {
        if event_registry().is_known(event_name) {
            // Known event — check the declared BIG-IP version range
            // (explicit data, or the 15.0 axis baseline) against the
            // session's target release (the oldest-supported default when
            // nothing pins it).
            let target = self
                .site
                .library_versions
                .bigip_version
                .clone()
                .or_else(|| {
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
                self.out.push(Diagnostic::new(
                    Producer::Analyser,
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
        self.out.push(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule1002,
            tok.span,
            format!("Unknown iRules event '{event_name}'. Check the event name spelling."),
            Severity::Warning,
        ));
    }

    /// **IRULE2003.** Unsafe iRules command (context escalation).
    fn emit_irule2003_unsafe_command(&mut self, cmd_name: &str, cmd_tok: Token) {
        let is_unsafe = self.site.registry.is_unsafe(cmd_name);
        if !is_unsafe {
            return;
        }
        self.out.push(Diagnostic::new(
            Producer::Analyser,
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
    fn emit_irule3102_unnormalised_getter(&mut self) {
        let Some(original) = self.site.original_invocation() else {
            return;
        };
        let command_token = self.site.command_token;
        let fires = original.with_schema(|schema| {
            let arguments = schema.words.arguments();
            let values = (0..arguments.exact_argv_len()?)
                .map(|ordinal| {
                    let word = arguments.get(ordinal)?;
                    let bytes = word
                        .literal()
                        .map(str::as_bytes)
                        .or_else(|| word.native_bytes())?;
                    Some(std::str::from_utf8(bytes).ok()?.to_owned())
                })
                .collect::<Option<Vec<_>>>()?;
            crate::irules_checks::is_unnormalised_getter(
                &schema.semantics.options.keyword_table(),
                &values,
            )
            .then_some(())
        });
        if fires != Some(Some(())) {
            return;
        }
        self.out.push(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule3102,
            command_token.span,
            crate::irules_checks::format_message(original.command()),
            Severity::Warning,
        ));
    }

    /// **IRULE1003.** Deprecated iRules event referenced by `when`.
    fn emit_irule1003_deprecated_event(&mut self, event_name: &str, tok: Token) {
        let target = self
            .site
            .library_versions
            .bigip_version
            .clone()
            .or_else(|| {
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
        self.out.push(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule1003,
            tok.span,
            format!("'{event_name}' event is deprecated{since}."),
            Severity::Warning,
        ));
    }

    /// **IRULE1004.** An event-handler command whose registry policy requires
    /// an explicit priority has omitted its priority keyword.
    fn emit_irule1004_missing_priority(&mut self, cmd_name: &str, cmd_tok: Token, keyword: &str) {
        self.out.push(Diagnostic::new(Producer::Analyser,
                DiagCode::Irule1004,
                cmd_tok.span,
                format!(
                    "'{cmd_name}' missing an explicit {keyword}. Add '{keyword} <N>' to control execution order.",
                ),
                Severity::Hint,
            ));
    }

    /// **IRULE2101.** Heavy `regexp` in a high-frequency event.
    fn emit_irule2101_heavy_regex(&mut self, cmd_name: &str, cmd_tok: Token, event: Option<&str>) {
        if cmd_name != "regexp" {
            return;
        }
        let Some(event) = event else { return };
        if !is_hot_event(event) {
            return;
        }
        self.out.push(Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule2101,
            cmd_tok.span,
            format!(
                "'regexp' in {event} may be expensive at high traffic volumes. \
                 Consider 'string match', 'switch -glob', or a data-group lookup."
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
        if cmd_name != "log" || self.site.suppressed {
            return;
        }
        let Some(event) = event else { return };
        if !is_hot_event(event) {
            return;
        }
        self.out.push(Diagnostic::new(
            Producer::Analyser,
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
pub(super) fn suppresses_in_bodies(site: &SiteContext<'_>) -> bool {
    let SiteContext {
        command: cmd_name,
        args,
        tokens: arg_tokens,
        command_token: cmd_tok,
        registry,
        ..
    } = *site;
    // Cheap gates first: only an iRules event body can hold the `log`
    // this suppresses, and a command that selects a body from a
    // selector has at least those two words.
    if args.len() < 2 || site.enclosing.is_none() {
        return false;
    }
    let Some(selectors) = irules_branch_selector_words(site) else {
        return false;
    };
    let flags = site.memo(|| {
        DebugFlags(collect_debug_flag_names(
            registry,
            site.source,
            site.bindings,
            site.file_lexer_config,
            site.generation,
        ))
    });
    let DebugFlags((flags, open)) = flags.as_ref();
    let bindings = site.bindings.source_bindings_ref();
    let ingress = bindings.invocation_at_source(cmd_name, cmd_tok.span.start());
    for index in selectors {
        if let Some(token) = arg_tokens.get(index) {
            for access in bindings.variable_accesses_in_span(token.span) {
                let place = tcl_binding::var_resolve::resolve_substitution_access(
                    &access.original_spelling,
                    &access.variable_context,
                    registry,
                    tcl_registry::TraceOperation::Read,
                );
                if tcl_unit::connection_scope::cell_from_place(&place)
                    .is_some_and(|cell| *open || flags.contains(&cell))
                    || names_static_variable(&access.original_spelling)
                    || (!place.dynamic
                        && place.is_global()
                        && tcl_registry::f5::namespace_storage_domain(
                            tcl_registry::f5::BigIpExecutionContext::TmmIRule,
                            &place.ns,
                        ) == tcl_registry::f5::VariableStorageDomain::WorkerNamespace)
                {
                    return true;
                }
            }
        }
        let Some(word) = args.get(index) else {
            continue;
        };
        // A hint can be suppressed for unresolved named reads in a nested
        // command. Direct lexical references above use their actual cells.
        let expression = tcl_syntax::expr::parser::parse_expr_for_profile(word, Some(site.profile));
        // This is suppress-only advisory evidence. Structural expression
        // references can be considered even when execution has not been
        // proved; their cell still needs the retained point binding context.
        let direct_flag = expression.vars_parsed_only().iter().any(|name| {
            let place = tcl_binding::var_resolve::resolve_literal_access(
                name,
                &ingress.variable_context,
                false,
                registry,
                tcl_registry::TraceOperation::Read,
            );
            tcl_unit::connection_scope::cell_from_place(&place)
                .is_some_and(|cell| *open || flags.contains(&cell))
                || names_static_variable(name)
                || (!place.dynamic
                    && place.is_global()
                    && tcl_registry::f5::namespace_storage_domain(
                        tcl_registry::f5::BigIpExecutionContext::TmmIRule,
                        &place.ns,
                    ) == tcl_registry::f5::VariableStorageDomain::WorkerNamespace)
        });
        if direct_flag
            || expression
                .command_texts()
                .iter()
                .any(|text| mentions_static_variable(text))
        {
            return true;
        }
    }
    false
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
fn irules_branch_selector_words(site: &SiteContext<'_>) -> Option<Vec<usize>> {
    let SiteContext {
        command: cmd_name,
        args,
        registry,
        ..
    } = *site;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let traits = registry.invocation_traits(
        cmd_name,
        &words,
        Some(site.generation.context().authoring_query()),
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
            .map(|(index, _)| index)
            .collect(),
    )
}

/// Whether a selector mentions a worker namespace while no flag inventory
/// is required. Exact setup-event definitions below use the shared Tcl cells.
fn mentions_static_variable(word: &str) -> bool {
    word.contains("static::")
}

/// Whether a written variable name selects BIG-IP's `static::` namespace.
/// Suppress-only advisory evidence, like [`mentions_static_variable`]: under
/// the fresh rule-load realm an entered event body's frame leaves a relative
/// name's current namespace unproved, but a decision on a `static::` flag is
/// still the gate IRULE5001 prescribes, and over-suppressing a hint is the
/// safe direction.
fn names_static_variable(name: &str) -> bool {
    tcl_syntax::naming::written_command_parts(name.as_bytes())
        .qualifiers
        .first()
        .is_some_and(|namespace| *namespace == b"static")
}

/// Possible debug flags from infrequently invoked handlers. Reuse the source
/// kernel's positioned bindings and shared analysis CFG, including possible
/// body regions, instead of reparsing command heads or introducing a walker.
fn collect_debug_flag_names(
    registry: FactView<'_>,
    source: &str,
    resolver: &tcl_binding::realm::CommandBindingRealm,
    config: tcl_lexer::LexerConfig,
    metadata: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> (Vec<tcl_unit::connection_scope::EventCell>, bool) {
    use tcl_registry::events::EventExecutionMultiplicity;
    let mut names = std::collections::HashSet::new();
    let mut open = false;
    let bindings = resolver.source_bindings_ref();
    let declarations =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    for candidate in declarations.iter().flat_map(|command| {
        bindings
            .deferred_rule_declaration_candidates(command.span.start())
            .into_iter()
            .flatten()
    }) {
        let tcl_registry::events::IrulesTopLevelDeclaration::Event { event, .. } =
            &candidate.declaration
        else {
            continue;
        };
        if !matches!(
            event_registry().execution_multiplicity(event),
            EventExecutionMultiplicity::OncePerWorkerEpoch
                | EventExecutionMultiplicity::OncePerConnection
        ) {
            continue;
        }
        let Some(body) = &candidate.body else {
            continue;
        };
        let Some(selected) = bindings.selected_source(body) else {
            continue;
        };
        let lowerer = tcl_lowering::lowering::Lowerer::with_config(registry, config)
            .with_dialect(registry.profile())
            .with_context_registry(std::sync::Arc::clone(metadata));
        let mut lowerer = match resolver.resolved_source_input() {
            Some(input) => lowerer.with_resolved_analysis_input(input.for_nested_source()),
            None => lowerer,
        };
        let Ok(text) = body.try_text() else {
            continue;
        };
        let mut script = lowerer.lower_into_script_with_bindings(text, body.base(), "::", selected);
        script.executed_source = Some(std::sync::Arc::new(body.clone()));
        let name = format!("::when::{event}");
        let namespace = tcl_binding::command_binding::ir::ExecutionNamespace::exact("::");
        let cfg = match resolver.resolved_source_input() {
            Some(input) => {
                let input = input.for_nested_source();
                tcl_lowering::cfg_builder::build_analysis_body_for_input(
                    &name,
                    &script,
                    namespace,
                    registry,
                    input.lexer_config(),
                    &input,
                )
            }
            None => tcl_lowering::cfg_builder::build_analysis_body(
                &name,
                &script,
                namespace,
                registry,
                config,
                std::sync::Arc::clone(metadata),
            ),
        };
        let points = tcl_binding::place_bridge::build_point_resolve_contexts_with_entry(
            &cfg,
            tcl_binding::var_resolve::event_resolve_context(event),
            registry,
        );
        for (&block_id, block) in &cfg.blocks {
            for (index, statement) in block.statements.iter().enumerate() {
                open |= has_unseen_effects(statement, registry);
                for place in tcl_binding::place_bridge::def_places_with_continuation(
                    statement,
                    points.before_statement(block_id, index),
                    points.after_statement(block_id, index),
                    registry,
                ) {
                    if let Some(name) = tcl_unit::connection_scope::cell_from_place(&place) {
                        names.insert(name);
                    }
                }
            }
        }
    }
    (names.into_iter().collect(), open)
}

/// A statement whose writes the flag index cannot see: a barrier, an opaque
/// native call, or a call whose script bodies lowering left unlowered (a
/// `switch` with no single layout under 8.4, BIGIP-NAME-074).
fn has_unseen_effects(
    statement: &tcl_binding::command_binding::ir::Statement,
    registry: FactView<'_>,
) -> bool {
    match statement {
        tcl_binding::command_binding::ir::Statement::Barrier { .. }
        | tcl_binding::command_binding::ir::Statement::NativeCall { .. } => true,
        tcl_binding::command_binding::ir::Statement::Call { args, .. } => {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            !registry
                .arg_indices_for_role(
                    statement.canonical_command_or_source(),
                    &words,
                    ArgRole::Body,
                )
                .is_empty()
        }
        _ => false,
    }
}

/// Is `$var_name` referenced in *body*?  Matches

/// Find the first `$var != 0` / `$var ne 0` / `0 != $var` / `0 ne $var`
/// comparison and return the bare variable name.  Uses leftmost-match,
/// alternation-A-then-B order.
fn find_loop_ne_zero(condition: &str) -> Option<String> {
    let b = condition.as_bytes();
    for i in 0..b.len() {
        if let Some(name) = match_dollar_ne_zero(b, i) {
            return Some(name);
        }
        if let Some(name) = match_zero_ne_dollar(b, i) {
            return Some(name);
        }
    }
    None
}

/// `\$\{?(\w+)\}? \s* (?:!=|ne) \s* 0`
fn match_dollar_ne_zero(b: &[u8], mut p: usize) -> Option<String> {
    if b.get(p)? != &b'$' {
        return None;
    }
    p += 1;
    let braced = b.get(p) == Some(&b'{');
    if braced {
        p += 1;
    }
    let name_start = p;
    while p < b.len() && is_word_byte(b[p]) {
        p += 1;
    }
    if p == name_start {
        return None;
    }
    let name = String::from_utf8_lossy(&b[name_start..p]).into_owned();
    if braced && b.get(p) == Some(&b'}') {
        p += 1;
    }
    p = skip_ws(b, p);
    p = match_ne_op(b, p)?;
    p = skip_ws(b, p);
    if b.get(p) == Some(&b'0') {
        Some(name)
    } else {
        None
    }
}

/// `0 \s* (?:!=|ne) \s* \$\{?(\w+)\}?`
fn match_zero_ne_dollar(b: &[u8], mut p: usize) -> Option<String> {
    if b.get(p)? != &b'0' {
        return None;
    }
    p += 1;
    p = skip_ws(b, p);
    p = match_ne_op(b, p)?;
    p = skip_ws(b, p);
    if b.get(p)? != &b'$' {
        return None;
    }
    p += 1;
    let braced = b.get(p) == Some(&b'{');
    if braced {
        p += 1;
    }
    let name_start = p;
    while p < b.len() && is_word_byte(b[p]) {
        p += 1;
    }
    if p == name_start {
        return None;
    }
    Some(String::from_utf8_lossy(&b[name_start..p]).into_owned())
}

/// Match `!=` or `ne`, returning the position past the operator.
fn match_ne_op(b: &[u8], p: usize) -> Option<usize> {
    let is_ne = (b.get(p) == Some(&b'!') && b.get(p + 1) == Some(&b'='))
        || (b.get(p) == Some(&b'n') && b.get(p + 1) == Some(&b'e'));
    is_ne.then_some(p + 2)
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
