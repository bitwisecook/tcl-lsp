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

//! The shipped set as a whole: the environments assembled from it, and the
//! cross-editor static source display its surfaces' rows support.

use std::sync::Arc;

use tcl_dialect::model::{EnvironmentRegistry, Family, SpecProvider, SurfaceQuery};
use tcl_registry::model::{ContextRegistry, KeyedVersions, registry_for_environment};
use tcl_registry::registry::ControlArmSemantics;
use tcl_registry::resolved_invocation::ResolvedInvocation;
use tcl_registry::{ArgRole, CommandRegistry, CommandSpec, SubCommand, Traits};

fn install() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}

fn new_registry_for(profile_name: &str) -> Arc<ContextRegistry> {
    let environments = EnvironmentRegistry::compiled();
    let definition = environments.resolve(profile_name).expect(profile_name);
    let identity = environments.identity_of(&definition);
    registry_for_environment(&definition, &identity, &KeyedVersions::default())
}

/// The new-model-only environments behave sensibly even though no old
/// profile pins them, and the placement model decides the whole Tk
/// surface at the generation boundary: the `tk` environment ships Tk
/// **ambient** (`wish`), every plain-Tcl environment **hosts** it
/// (visible under the open world, W120 nagging), and a **closed**
/// world assembles none of it.
#[test]
fn the_tk_environment_hosts_tk_without_a_vendor_bit() {
    install();
    let tk = new_registry_for("tk");
    assert!(tk.resolve_command("button").is_some());
    assert!(tk.resolve_command("lmap").is_some(), "core rides along");
    assert!(tk.context().placement_is_ambient("Tk"));
    // Hosted, and still resolvable: §5.3's lenient open world.
    for hosted in ["tcl", "tcl8.6", "tcl9.0"] {
        let generation = new_registry_for(hosted);
        assert!(generation.resolve_command("button").is_some(), "{hosted}");
        assert!(!generation.context().placement_is_ambient("Tk"), "{hosted}");
        assert!(generation.context().can_host_package("Tk"), "{hosted}");
    }
    // Closed worlds assemble no Tk at all — `package require` is not
    // part of any of these languages, so the surface was never
    // callable there (the one enumerated delta; see
    // `old_available_after_p3`).
    for closed in ["f5-irules", "bpf", "spectcl"] {
        let generation = new_registry_for(closed);
        for name in ["button", "wm", "pack", "ttk::treeview"] {
            assert!(
                generation.resolve_command(name).is_none(),
                "`{name}` under `{closed}`"
            );
        }
        assert!(!generation.context().can_host_package("Tk"), "{closed}");
    }
    // …and the closure is exactly Tk-shaped: the core surface and the
    // environment's own words are untouched.
    let spectcl = new_registry_for("spectcl");
    assert!(spectcl.resolve_command("lmap").is_some());
    assert!(spectcl.resolve_command("option").is_some(), "spectcl word");
}

#[test]
fn static_display_extends_real_regex_option_rows_without_reordering_existing_union() {
    install();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let before = tcl_registry::source_navigation::static_tcl_source_display(&registry)
        .expect("authored source display");
    // The union follows the regex commands' order, and `regsub` (the
    // last) brings its own `-command` row (Tcl 9.0), so a row is added to
    // `regsub` for the extension to land after the whole existing union.
    registry.insert(tcl_registry::CommandSpec {
        name: "regsub",
        pattern_type: Some(tcl_registry::PatternType::Regex),
        options: &[tcl_registry::hover::OptionSpec {
            name: "-sourcefuture",
            ..tcl_registry::hover::OptionSpec::DEFAULT
        }],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let after = tcl_registry::source_navigation::static_tcl_source_display(&registry).unwrap();
    assert_eq!(
        &after.regex_options[..before.regex_options.len()],
        &before.regex_options
    );
    assert_eq!(after.regex_options.last(), Some(&"-sourcefuture"));
    registry.insert(tcl_registry::CommandSpec {
        name: "unrelated_source_pattern",
        pattern_type: Some(tcl_registry::PatternType::Regex),
        options: &[tcl_registry::hover::OptionSpec {
            name: "-foreignsource",
            ..tcl_registry::hover::OptionSpec::DEFAULT
        }],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert_eq!(
        tcl_registry::source_navigation::static_tcl_source_display(&registry),
        Some(after)
    );
}

/// The shipped default build carries every row the static display recipe
/// checks (Tcl's `oo::objdefine` among the class definers, itcl's class).
#[test]
fn the_shipped_default_build_supports_the_static_display() {
    install();
    assert!(
        tcl_registry::source_navigation::static_tcl_source_display(
            &tcl_registry::CommandRegistry::build_default()
        )
        .is_some()
    );
}

/// **C7 decision sweep**: measure, over every catalogue profile ×
/// store name × subcommand spelling, whether replacing the hint
/// *walk* with proved-single-winner selection (the winner's own
/// subcommand-else-command hints and nothing else) preserves the
/// shipped hints. Wave 3 recorded `classvariable`/`next` under `bpf`
/// as counterexamples at the model primitive; this test is the
/// evidence gate: it prints every divergence and fails the collapse
/// while any exists, so C7 completes only when the catalogue's hints
/// genuinely live on the winning specs.
#[test]
fn c7_hint_walk_counterexamples() {
    use tcl_dialect::DialectProfile;
    use tcl_registry::side_effects::SideEffect;

    fn winner_only(
        generation: &ContextRegistry,
        command: &str,
        subcommand: Option<&str>,
    ) -> Option<Vec<SideEffect>> {
        let spec = generation
            .context()
            .resolve_spec(generation.commands().facts(), command)?;
        if let Some(sub_name) = subcommand
            && let Some(sub) = spec.resolve_subcommand(sub_name)
            && !sub.side_effects.lower_bound().is_empty()
        {
            return Some(sub.side_effects.lower_bound().to_vec());
        }
        (!spec.side_effects.lower_bound().is_empty())
            .then(|| spec.side_effects.lower_bound().to_vec())
    }

    install();
    let mut divergences: Vec<String> = Vec::new();
    for profile in DialectProfile::all() {
        let generation = new_registry_for(profile.name);
        let store = generation.commands();
        for name in store.command_names() {
            let mut sub_names: Vec<Option<&str>> = vec![None];
            for spec in store.specs(name) {
                sub_names.extend(spec.subcommands.iter().map(|sub| Some(sub.name)));
            }
            sub_names.sort_unstable();
            sub_names.dedup();
            for subcommand in sub_names {
                let walked = tcl_registry::model::side_effect_hints_in_context(
                    store.facts(),
                    Some(generation.context()),
                    name,
                    subcommand,
                )
                .map(<[SideEffect]>::to_vec);
                if walked != winner_only(&generation, name, subcommand) {
                    divergences.push(format!("`{name}` {subcommand:?} under `{}`", profile.name));
                }
            }
        }
    }
    assert!(
        !divergences.is_empty(),
        "proved-single-winner hint selection now matches the walk everywhere — \
         C7 can complete: collapse the walk onto the proved winner"
    );
    println!(
        "C7 walk-vs-proved-winner divergences ({} total): {}",
        divergences.len(),
        divergences.join(", ")
    );
}

/// `dict with` / `dict update` arg 0 (the dict variable) plays
/// both `VarRead` and `VarWrite` roles. This is emitted via
/// duplicate `(idx, role)` rows in the resolver (the multi-role
/// observable behaviour is what consumers query).
/// `DEFERS_BODY` marks the commands that **store** a body rather than
/// run it, and it is the fail-safe direction that matters: a consumer
/// asking "can an unreadable body word cost me the proof that this call
/// completes?" must get `yes` for everything that has not declared
/// otherwise.
///
/// `BodyKind` cannot answer this — `proc` and `uplevel` are both
/// `Structural`, because that descriptor answers *which frame*, not
/// *when* — and neither can the absence of `control_arm_semantics`, which
/// `uplevel` / `oo::define` share with `proc`. `apply`'s lambda position
/// is a typed frame boundary; it still declares no `DEFERS_BODY`,
/// which is what this test checks.
#[test]
fn defers_body_marks_only_stored_bodies() {
    use tcl_registry::body_kind::BodyKind;
    install();
    let mut reg = CommandRegistry::build_default();
    assert!(
        reg.get("proc")
            .unwrap()
            .traits
            .contains(Traits::DEFERS_BODY),
        "`proc` stores its body for a later call"
    );
    // Every command that runs its script as part of the same call — all
    // of which lack control-arm semantics exactly as `proc` does.
    for name in ["uplevel", "apply", "oo::define", "oo::objdefine", "eval"] {
        let spec = reg.get(name).unwrap_or_else(|| panic!("{name} is known"));
        assert!(
            !spec.traits.contains(Traits::DEFERS_BODY),
            "{name} executes its script argument at this call"
        );
    }
    // The trap the flag exists to close: same `BodyKind`, opposite timing.
    assert_eq!(reg.get("proc").unwrap().body_kind, BodyKind::Structural);
    assert_eq!(reg.get("uplevel").unwrap().body_kind, BodyKind::Structural);
    // An iRules handler registration stores its body the same way.
    reg.load_irules();
    assert!(
        reg.get("when")
            .unwrap()
            .traits
            .contains(Traits::DEFERS_BODY)
    );
    // The flag is opt-in, so the silent default is the abstaining one.
    assert!(
        !CommandSpec::DEFAULT.traits.contains(Traits::DEFERS_BODY),
        "an undeclared command must never read as dormant"
    );
    assert!(
        !SubCommand::DEFAULT.traits.contains(Traits::DEFERS_BODY),
        "an undeclared subcommand must never read as dormant"
    );
}

/// Every shipped command carrying [`ArgRole::LambdaLiteral`] types that
/// position, so the analyser's "read the body only where the registry says
/// what running it means" gate is never the thing deciding a shipped
/// command's fate.
///
/// Pinned rather than assumed: `apply` is the only such
/// command today, so dropping that gate would change nothing here — but a
/// pack, or a future built-in, can carry the role without typing it, and
/// then the gate is what keeps an untyped script that runs *now* from
/// being walked into and claimed. This test says out loud that the shipped
/// set does not exercise it.
#[test]
fn every_shipped_lambda_position_is_typed() {
    install();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    let names: Vec<String> = reg.command_names().map(str::to_owned).collect();
    let mut seen = 0usize;
    for name in names {
        for argc in 1..=4 {
            let args = vec!["{{} {puts hi}}"; argc];
            for index in reg.arg_indices_for_role(&name, &args, ArgRole::LambdaLiteral) {
                seen += 1;
                assert!(
                    reg.control_arm_semantics(&name, &args, index).is_some(),
                    "{name}/{argc} carries a lambda at {index} without typing what running \
                         it means"
                );
            }
        }
    }
    assert!(seen > 0, "the sweep must not be vacuous");
}

/// Every command that carries an untyped [`ArgRole::Body`] position and
/// runs it *now*, pinned by name.
///
/// The analyser reads the absence of `DEFERS_BODY` as "this body runs as
/// part of this invocation" and lets such a body stop
/// its fall-through walk. That makes a *missing* `DEFERS_BODY` a silent
/// wrong answer rather than a missing one, so the inventory is pinned:
/// adding a Body-role command fails this test until its author puts it on
/// one of the two lists below, which is the moment to ask the question.
///
/// Store-only forms do not appear here — they carry `DEFERS_BODY` and the
/// sweep skips them. Commands the registry *types* do not appear either:
/// a typed arm is answered by [`ControlArmSemantics`], not by this trait.
///
/// Every entry was measured against tclsh 8.6.16 and 9.0.4, which agreed
/// byte-for-byte, with the shape `proc p {} { FORM {error stop}; set
/// ::reached 1 }`: `::reached` unset means the body ran here.
const BODY_RUNS_NOW: &[&str] = &[
    // Core Tcl: script evaluators and definition scripts.
    "::tcl::dict::for",
    "::tcl::dict::map",
    "::tcl::dict::update",
    "::tcl::dict::with",
    "eval",
    "oo::define",
    "oo::objdefine",
    "time",
    "timerate",
    "uplevel",
    // Runs its body now, but *absorbs* its completion — the harness
    // catches a failing test body and reports it. That is a completion
    // boundary, which is a typed answer this trait cannot give, so it
    // sits here and the walk over-abstains on it. Tracked separately.
    "tcltest::test",
    // tcllib: iterators and definition scripts. `clay::define` measured
    // with tcllib 2.0 clay on tclsh 8.6.18 and 9.0.4.
    "clay::define",
    "control::do",
    "fileutil::foreachLine",
    "lfilter",
    "snit::compile",
    "snit::type",
    "snit::widget",
    "snit::widgetadaptor",
    "stooop::class",
    "uri::register",
    // itcl: `class` runs its definition script; `body` and `configbody`
    // install a body against an already-declared member and look like
    // store-only forms, but no itcl is installable in this environment,
    // so they are recorded as unmeasured rather than marked on a guess.
    "itcl::body",
    "itcl::class",
    "itcl::configbody",
    // iRules: these run the script now, in a different flow context.
    "clientside",
    "peer",
    "serverside",
];

/// The gate for [`BODY_RUNS_NOW`]: no command may carry an untyped
/// `ArgRole::Body` position without an explicit stance on whether that
/// body runs now or is stored.
#[test]
fn every_untyped_body_role_declares_whether_its_body_runs_now() {
    install();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    let names: Vec<String> = reg.command_names().map(str::to_owned).collect();
    let mut unclassified: Vec<String> = Vec::new();
    let mut seen_runs_now = 0usize;
    for name in &names {
        // Role resolution is argv-shaped, so probe the argument counts a
        // grammar could take, and the leading words that select the
        // script-bearing subforms of the ensembles in this sweep. Both
        // questions are asked per shape, exactly as the analyser asks
        // them: `DEFERS_BODY` can live on a subcommand rather than the
        // command (`package ifneeded`), so a spec-level test would miss it.
        let mut untyped_body = false;
        for argc in 1..=6usize {
            for lead in ["x", "idle", "ifneeded", "0"] {
                let mut args = vec!["x"; argc];
                args[0] = lead;
                // One name can carry more than one spec, resolved by
                // dialect — `after` has a Tcl spec and an iRules one, and
                // a sweep that looked at only one would let the other lose
                // its trait unnoticed. Iterating the specs (rather than a
                // list of points) also keeps every probe at a point the
                // command actually resolves at: an unresolvable call
                // answers with an empty trait set, which is indistinguish-
                // able from a spec whose only trait was `DEFERS_BODY`
                // until it was dropped — precisely the regression this
                // gate exists to catch.
                for spec in reg.specs(name) {
                    // Probe at a point the spec actually resolves under:
                    // its own first row, or any Tcl release when it names
                    // no provider.
                    let point = spec.surface.and_then(|rows| rows.first()).map_or(
                        SurfaceQuery::any_release(Family::Tcl),
                        |row| match row.provider {
                            SpecProvider::Core(family) => SurfaceQuery::any_release(family),
                            SpecProvider::Package(_) => SurfaceQuery::any_release(Family::Tcl),
                        },
                    );
                    let traits = reg.invocation_traits(name, &args, Some(point));
                    if spec.traits.contains(Traits::DEFERS_BODY)
                            || traits.contains(Traits::DEFERS_BODY)
                            // A `CONTROL_FLOW` command is the registry's own
                            // business: the analyser refuses to walk one whose
                            // arm it cannot type rather than reading the body,
                            // so a malformed probe shape of `if` / `try` is
                            // not a missing stance.
                            || traits.contains(Traits::CONTROL_FLOW)
                    {
                        continue;
                    }
                    let Some(invocation) = reg.resolve_invocation(name, &args, Some(point)) else {
                        continue;
                    };
                    for index in invocation
                        .argument_roles()
                        .0
                        .into_iter()
                        .filter(|(_, role)| *role == ArgRole::Body)
                        .map(|(position, _)| {
                            invocation.semantics.argument_offset + usize::from(position)
                        })
                    {
                        if reg.control_arm_semantics(name, &args, index).is_none()
                            && !reg
                                .get_for_surface(name, Some(point))
                                .is_some_and(|selected| {
                                    has_authored_body_timing(selected, &invocation, &args, index)
                                })
                        {
                            untyped_body = true;
                        }
                    }
                }
            }
        }
        if !untyped_body {
            continue;
        }
        if BODY_RUNS_NOW.contains(&name.as_str()) {
            seen_runs_now += 1;
        } else {
            unclassified.push(name.clone());
        }
    }
    assert!(
        seen_runs_now > 0,
        "the sweep must not be vacuous — no runs-now command was reached"
    );
    assert!(
        unclassified.is_empty(),
        "these commands carry an untyped ArgRole::Body and declare no \
             stance: supply exact argument-sensitive script timing, store the body (give the spec \
             Traits::DEFERS_BODY, with an oracle row) or they run it now (add \
             them to BODY_RUNS_NOW, with an oracle row). Leaving them out \
             makes the analyser's fall-through walk treat their body as one \
             that can stop control — see issue #1672. Unclassified: {unclassified:?}"
    );
}

fn has_authored_body_timing(
    spec: &CommandSpec,
    invocation: &ResolvedInvocation<'_, '_>,
    arguments: &[&str],
    index: usize,
) -> bool {
    let (resolver, offset) = invocation
        .subcommand
        .resolved()
        .and_then(|selected| spec.subcommand(selected.canonical_name))
        .map_or((spec.script_timing_resolver, 0), |sub| {
            (sub.script_timing_resolver, 1)
        });
    resolver.is_some_and(|resolve| {
        resolve(tcl_registry::InvocationArguments::literals(
            arguments.get(offset..).unwrap_or(&[]),
        ))
        .iter()
        .any(|(position, _)| offset + usize::from(*position) == index)
    })
}

/// `DEFERS_BODY` and typed control-arm semantics are answers to different
/// questions, and today no command gives both: everything the registry
/// types (`if`, `switch`, `namespace eval`, `catch`, `try`, the loops,
/// `apply`'s lambda)
/// runs the arm it types.
///
/// That is *why* a consumer cannot currently observe which of the two
/// checks fires first — dropping either leaves every shipped command
/// classified the same. It is a property of today's data, not of the
/// question, so it is pinned rather than assumed: a future command that
/// stored a body the registry also typed as an arm would make the order
/// load-bearing, and this is the assertion that says so out loud before
/// the analyser silently starts trusting a dormant body's arm.
#[test]
fn no_command_both_defers_a_body_and_types_it_as_a_control_arm() {
    install();
    let mut reg = CommandRegistry::build_default();
    reg.load_irules();
    let deferring: Vec<String> = reg
        .command_names()
        .filter(|name| {
            reg.get(name)
                .is_some_and(|spec| spec.traits.contains(Traits::DEFERS_BODY))
        })
        .map(str::to_owned)
        .collect();
    assert!(!deferring.is_empty(), "the sweep must not be vacuous");
    // Positive control: the probe below has to be able to *see* a typed
    // arm, or the sweep proves nothing. Role resolution is argv-shaped, so
    // an empty argument list makes every command answer `None` — including
    // `if`. Probe each deferring command across the argument counts its
    // grammar could take instead.
    assert_eq!(
        reg.control_arm_semantics("if", &["{$c}", "{body}"], 1),
        Some(ControlArmSemantics::Selected),
        "the probe must detect a typed arm, else the sweep is inert"
    );
    for name in deferring {
        for argc in 1..=6 {
            let args = vec!["x"; argc];
            for index in 0..argc {
                assert_eq!(
                    reg.control_arm_semantics(&name, &args, index),
                    None,
                    "{name}/{argc} declares DEFERS_BODY but types argument {index} as a \
                         control arm; `unreadable_body_is_material`'s check order now decides \
                         its behaviour"
                );
            }
        }
    }
}

#[test]
fn shipped_vendor_profiles_report_their_command_surfaces() {
    use tcl_registry::model::ingress::static_context_for;
    tcl_catalogue::install().unwrap();
    for profile in ["f5-irules", "f5-iapps", "f5-tmsh"] {
        let owner = static_context_for(profile);
        let surface = owner
            .context()
            .vendor_command_surface(owner.commands())
            .expect("a shipped vendor surface");
        assert!(surface.command_count > 0, "{profile}");
        assert_eq!(
            surface.command_count,
            surface
                .namespaces
                .iter()
                .map(|(_, count)| *count)
                .sum::<usize>(),
            "{profile}",
        );
    }
    for profile in ["tcl", "tk"] {
        let owner = static_context_for(profile);
        assert!(
            owner
                .context()
                .vendor_command_surface(owner.commands())
                .is_none(),
            "{profile}"
        );
    }
}

#[test]
fn default_includes_stdlib_and_tcllib() {
    install();
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    // stdlib and tcllib are loaded by default
    assert!(reg.len() > 200);
}

#[test]
fn commands_naming_a_cmdprefix_declare_a_command_prefix() {
    // Drift guard: any command whose synopsis literally names a `cmdprefix`
    // argument must declare a `CommandPrefix` (static table, resolver, or
    // command-prefix option) so callbacks light up references / call-graph /
    // W123 / arity.  The allowlist holds genuinely-deferred callbacks that
    // still need modelling; it is empty now that the option-value
    // callbacks (`mime::getbody -command`, …) carry `OptionSpec` arrays.
    const DEFERRED_OPTION_PREFIX: &[&str] = &[];
    install();
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let mut gaps = Vec::new();
    for name in reg.command_names() {
        if DEFERRED_OPTION_PREFIX.contains(&name) {
            continue;
        }
        let spec = reg.get(name).expect("registered");
        let mut synopses: Vec<&str> = Vec::new();
        if let Some(h) = &spec.hover {
            synopses.extend(h.synopsis.iter().copied());
        }
        synopses.extend(spec.forms.iter().map(|f| f.synopsis));
        synopses.extend(spec.subcommands.iter().map(|s| s.synopsis));
        for syn in synopses {
            if !syn.to_ascii_lowercase().contains("cmdprefix") {
                continue;
            }
            // Probe with the synopsis words after the command name; a
            // declared prefix yields a non-empty result.  Strip the `?…?`
            // optionality markers so an option-value prefix
            // (`?-command cmdprefix?`) presents its bare `-command` /
            // `cmdprefix` words to the option scanner.
            let args: Vec<&str> = syn
                .split_whitespace()
                .skip(1)
                .map(|w| w.trim_matches('?'))
                .collect();
            if reg.command_prefixes(name, &args).is_empty() {
                gaps.push(format!("{name}: {syn}"));
            }
        }
    }
    gaps.sort();
    assert!(
        gaps.is_empty(),
        "commands whose synopsis names a cmdprefix but declare no CommandPrefix:\n{}",
        gaps.join("\n"),
    );
}
