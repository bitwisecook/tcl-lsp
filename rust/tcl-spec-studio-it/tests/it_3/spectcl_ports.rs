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

//! The equivalence gate for the twelve `.tclspec` ports.
//!
//! Every file in `docs/design/spec-dsl-examples/` names the `.rs` it was
//! ported from. This test loads each pack through [`spectcl::evaluate_pack`],
//! seeds a draft from the result with the ordinary
//! [`draft::from_command_spec`](tcl_spec_studio::draft::from_command_spec),
//! and compares it **field by field** against the draft
//! [`tcl_spec_studio::load_command`] seeds from the shipped spec — the same
//! comparison the studio's own round-trip makes.
//!
//! ## What "unequal" is allowed to mean
//!
//! A field may differ only when the port itself says so, and every such field
//! is listed in [`PORTS`] below with its reason. There are exactly three kinds:
//!
//! 1. **Native hooks the DSL replaces with a Tcl body or a derivation.** The
//!    draft model records a function-pointer field as "the defining Rust
//!    expression could not be recovered", so a *set* field compares equal
//!    whatever set it — but a field the pack **removes** (`oo::class`'s
//!    `arg_role_resolver`, derived `from-manufacturers`; `if`'s two hooks,
//!    derived from `clause_grammar`) changes the `__unrenderable` list, and
//!    that difference is the port's whole point.
//! 2. **Deliberately partial ports.** `string.tclspec` declares four of the
//!    shipped ensemble's twenty-four subcommands and says so in its header.
//! 3. **Data the shipped spec carries and the port does not transcribe**, or
//!    vice versa. Each is named individually — an unexplained difference
//!    fails.
//!
//! Anything not in the table is a real divergence and fails the test.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::Value;
use tcl_spec_studio::spectcl;
use tcl_spec_studio::{draft, load_command, schema};

/// One command inside a ported pack.
struct PortedCommand {
    /// The command name, as both the pack and the registry spell it.
    name: &'static str,
    /// A dialect profile the shipped spec is visible in.
    dialect: &'static str,
    /// Top-level draft keys allowed to differ, each with its reason.
    unequal: &'static [(&'static str, &'static str)],
    /// Subcommand-level draft keys allowed to differ, as
    /// `(subcommand, key, reason)`.
    unequal_subcommand: &'static [(&'static str, &'static str, &'static str)],
    /// When set, only these subcommands are compared — the port is
    /// deliberately partial and the `subcommands` key is checked per named
    /// subcommand instead of as a whole.
    subcommand_subset: &'static [&'static str],
}

const NONE: &[(&str, &str)] = &[];

/// Why the `oo::class` port's manufacturing subcommands carry no
/// `world_effects` / `state_transitions`: a pack can author neither. The
/// world-effect block loads only `composition` (the `callback` and
/// `dynamic_fallback` rows are typed facts no pack constructs), and the
/// shipped transitions are `CommandBinding::Define` / `ObjectDispatch::Create`
/// facts from a native resolver: no `-native` state-transition resolver id
/// ships, and a resolver body states variable-cell aliases only
/// (`docs/design/spec-dsl-examples/README.md`, "What a pack cannot author").
/// Declaring the descriptors without those facts would claim a smaller
/// footprint than the command has, so the port leaves them out.
const OO_CLASS_FACTORY_DESCRIPTORS: &str = "the shipped subcommand's `world_effects` and \
     `state_transitions` descriptors, which a pack cannot author (see \
     `OO_CLASS_FACTORY_DESCRIPTORS`); the port states the legacy `side_effect` and \
     `defines_command_at` facts instead";
const NO_SUBS: &[(&str, &str, &str)] = &[];

/// Why a port's `world_effects_knowledge` differs wherever its
/// `world_effects` is a descriptor the port does not transcribe: the
/// completeness travels on the `world_effects` row, so a port without the
/// row states none (issue #1712).
/// The same for `result_stability_knowledge` beside an untranscribed
/// `result_stability`.
const UNTRANSCRIBED_STABILITY_KNOWLEDGE: &str = "the completeness of a shipped \
     `result_stability` claim the port does not transcribe; it is spelled on that \
     row, so the port states none";
/// The same for `completion_knowledge` beside an untranscribed `completion`.
const UNTRANSCRIBED_COMPLETION_KNOWLEDGE: &str = "the completeness of a shipped \
     `completion` descriptor the port does not transcribe; it is spelled on that \
     row, so the port states none";
/// The same for `state_transitions_knowledge` beside an untranscribed
/// `state_transitions`.
const UNTRANSCRIBED_TRANSITION_KNOWLEDGE: &str = "the completeness of a shipped \
     `state_transitions` descriptor the port does not transcribe; it is spelled on \
     that row, so the port states none";
const UNTRANSCRIBED_WORLD_KNOWLEDGE: &str = "the completeness of a shipped \
     `world_effects` descriptor the port does not transcribe; it is spelled on that \
     row, so the port states none";

/// Why a port leaves out a shipped `successful_handler`: the DSL recognises
/// `successful_handler -native …`, but deliberately excludes it from
/// pack-authored strong analysis — a catalogue pack cannot certify the
/// converged runtime implementation identity, storage and observer
/// boundaries it asserts, so the loader reports a semantic exclusion
/// (`docs/design/spec-dsl-examples/README.md`). Writing it in the port would
/// exclude the command rather than reproduce the field.
const SUCCESSFUL_HANDLER: &str = "the shipped spec's `successful_handler` engine contract, which a pack may not author for strong analysis (see `SUCCESSFUL_HANDLER`); the port does not transcribe it";

/// Why a port leaves out a shipped `native_compilation` recipe.
const NATIVE_COMPILATION: &str = "the shipped spec carries a `native_compilation` recipe (its native compileProc registration), which SpecTcl has no surface for; the port does not transcribe it";
const ALL_SUBS: &[&str] = &[];

struct Port {
    file: &'static str,
    commands: &'static [PortedCommand],
}

const PORTS: &[Port] = &[
    Port {
        file: "lsort.tclspec",
        commands: &[PortedCommand {
            name: "lsort",
            dialect: "tcl9.1",
            unequal: &[("__unrenderable", NATIVE_COMPILATION)],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "foreach.tclspec",
        commands: &[PortedCommand {
            name: "foreach",
            dialect: "tcl9.1",
            unequal: &[
                (
                    "__unrenderable",
                    "the shipped spec declares its value-transfer `semantics` (the \
                 explicit iteration declaration of \
                 `docs/design/compiler/value-transfers.md`); the port does \
                 not transcribe it, so it stays on the unrenderable list. \
                 Every field the port does carry matches",
                ),
                ("successful_handler", SUCCESSFUL_HANDLER),
            ],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "switch.tclspec",
        commands: &[PortedCommand {
            name: "switch",
            dialect: "tcl9.1",
            unequal: &[
                ("__unrenderable", NATIVE_COMPILATION),
                ("successful_handler", SUCCESSFUL_HANDLER),
            ],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "if.tclspec",
        commands: &[PortedCommand {
            name: "if",
            dialect: "tcl9.1",
            unequal: &[
                (
                    "__unrenderable",
                    "the shipped spec carries the compiler-owned `native_lowering` \
                     descriptor (the native-tier shape stamped beside the lowering \
                     hook); SpecTcl has no surface for it, so it stays on the \
                     unrenderable list and the port does not transcribe it. Every \
                     field the port does carry matches",
                ),
                ("successful_handler", SUCCESSFUL_HANDLER),
            ],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "upvar.tclspec",
        commands: &[PortedCommand {
            name: "upvar",
            dialect: "tcl9.1",
            unequal: &[
                (
                    "__unrenderable",
                    "the shipped spec carries the compiler-owned `native_lowering` \
                 descriptor (the native-tier shape stamped beside the lowering \
                 hook); SpecTcl has no surface for it, so it stays on the \
                 unrenderable list and the port does not transcribe it. Every \
                 field the port does carry matches",
                ),
                ("completion_knowledge", UNTRANSCRIBED_COMPLETION_KNOWLEDGE),
            ],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "geturl.tclspec",
        commands: &[
            PortedCommand {
                name: "uri::geturl",
                dialect: "tcl9.1",
                unequal: &[(
                    "surface",
                    "the port is faithful to the `.rs` (`surface: None`), but the shipped registry states a tcllib command's surface at REGISTRATION time — `tcllib_command_specs` gives every tcllib command the Tcl core rows its modules need, since a tcllib module is a `package require` away and the F5 embedded surfaces have none. A pack loader installing into a registry would apply the same blanket rule; the spec field itself matches",
                )],
                unequal_subcommand: NO_SUBS,
                subcommand_subset: ALL_SUBS,
            },
            PortedCommand {
                name: "http::geturl",
                dialect: "tcl9.1",
                unequal: NONE,
                unequal_subcommand: NO_SUBS,
                subcommand_subset: ALL_SUBS,
            },
        ],
    },
    Port {
        file: "irules-http-header.tclspec",
        commands: &[PortedCommand {
            name: "HTTP::header",
            dialect: "f5-irules",
            unequal: &[(
                "traits",
                "the shipped registry adds REQUIRES_HTTP_CONTEXT at registration \
                 (irules/mod.rs's http_context() wrapper over IRULES_SPECS — \
                 pack-level curation, the IRULE1201 source of truth), not in the \
                 spec literal. The port is faithful to the .rs; a pack loader \
                 installing into the iRules registry applies the same wrapper \
                 policy, exactly like the tcllib dialect fill above",
            )],
            unequal_subcommand: &[
                ("value", "successful_handler", SUCCESSFUL_HANDLER),
                ("values", "successful_handler", SUCCESSFUL_HANDLER),
            ],
            // Every subcommand, compared field by field, so the two
            // `successful_handler` rows above are the only ones excused.
            subcommand_subset: &[
                "at",
                "count",
                "exists",
                "insert",
                "insert_modssl_fields",
                "is_keepalive",
                "is_redirect",
                "lws",
                "names",
                "remove",
                "replace",
                "sanitize",
                "value",
                "values",
            ],
        }],
    },
    Port {
        file: "return.tclspec",
        commands: &[PortedCommand {
            name: "return",
            dialect: "tcl9.1",
            unequal: &[
                (
                    "__unrenderable",
                    "the shipped spec carries the compiler-owned `native_lowering` \
                 descriptor, unrenderable in SpecTcl exactly as for `if` and \
                 `upvar`; every field the port does carry matches",
                ),
                ("world_effects_knowledge", UNTRANSCRIBED_WORLD_KNOWLEDGE),
                (
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
            ],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "snit-type.tclspec",
        commands: &[PortedCommand {
            name: "snit::type",
            dialect: "tcl9.1",
            unequal: &[(
                "surface",
                "the port is faithful to the `.rs` (`surface: None`), but the shipped registry states a tcllib command's surface at REGISTRATION time — `tcllib_command_specs` gives every tcllib command the Tcl core rows its modules need, since a tcllib module is a `package require` away and the F5 embedded surfaces have none. A pack loader installing into a registry would apply the same blanket rule; the spec field itself matches",
            )],
            unequal_subcommand: NO_SUBS,
            subcommand_subset: ALL_SUBS,
        }],
    },
    Port {
        file: "oo-class.tclspec",
        commands: &[PortedCommand {
            name: "oo::class",
            dialect: "tcl9.1",
            unequal: &[(
                "__unrenderable",
                "the shipped `oo::class` carries a `native_compilation` recipe, which \
                 SpecTcl has no surface for; the port does not transcribe it",
            )],
            unequal_subcommand: &[
                ("create", "__unrenderable", OO_CLASS_FACTORY_DESCRIPTORS),
                (
                    "create",
                    "world_effects_knowledge",
                    UNTRANSCRIBED_WORLD_KNOWLEDGE,
                ),
                (
                    "create",
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
                ("new", "__unrenderable", OO_CLASS_FACTORY_DESCRIPTORS),
                (
                    "new",
                    "world_effects_knowledge",
                    UNTRANSCRIBED_WORLD_KNOWLEDGE,
                ),
                (
                    "new",
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
                (
                    "createWithNamespace",
                    "world_effects_knowledge",
                    UNTRANSCRIBED_WORLD_KNOWLEDGE,
                ),
                (
                    "createWithNamespace",
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
                (
                    "createWithNamespace",
                    "__unrenderable",
                    OO_CLASS_FACTORY_DESCRIPTORS,
                ),
            ],
            subcommand_subset: &["create", "new", "createWithNamespace"],
        }],
    },
    Port {
        file: "string.tclspec",
        commands: &[PortedCommand {
            name: "string",
            dialect: "tcl9.1",
            unequal: &[(
                "__unrenderable",
                "the shipped `string` carries `completion`, `world_effects`, \
                 `state_transitions`, `dispatch_dependencies` and \
                 `result_stability` descriptors that arrived with the \
                 completion-code and stable-call-CSE work. SpecTcl has no \
                 surface for any of them yet — the loader already reports \
                 `world_effects` / `state_transitions` rows as \"not yet \
                 loadable; dropped\" — so they stay on the unrenderable list \
                 and the port does not transcribe them. Every field the port \
                 does carry matches",
            )],
            unequal_subcommand: &[
                (
                    "length",
                    "__unrenderable",
                    "the same five descriptors, declared per-subcommand on \
                     `string length`; unrenderable for the same reason",
                ),
                ("length", "successful_handler", SUCCESSFUL_HANDLER),
                (
                    "length",
                    "world_effects_knowledge",
                    UNTRANSCRIBED_WORLD_KNOWLEDGE,
                ),
                (
                    "length",
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
                (
                    "length",
                    "completion_knowledge",
                    UNTRANSCRIBED_COMPLETION_KNOWLEDGE,
                ),
                (
                    "length",
                    "result_stability_knowledge",
                    UNTRANSCRIBED_STABILITY_KNOWLEDGE,
                ),
                ("is", "__unrenderable", NATIVE_COMPILATION),
                (
                    "map",
                    "__unrenderable",
                    "the shipped `string map` declares the same `completion`, \
                     `world_effects`, `state_transitions`, `dispatch_dependencies` \
                     and `result_stability` descriptors as `string length`; \
                     unrenderable for the same reason",
                ),
                ("map", "successful_handler", SUCCESSFUL_HANDLER),
                (
                    "map",
                    "world_effects_knowledge",
                    UNTRANSCRIBED_WORLD_KNOWLEDGE,
                ),
                (
                    "map",
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
                (
                    "map",
                    "completion_knowledge",
                    UNTRANSCRIBED_COMPLETION_KNOWLEDGE,
                ),
                (
                    "map",
                    "result_stability_knowledge",
                    UNTRANSCRIBED_STABILITY_KNOWLEDGE,
                ),
                ("range", "successful_handler", SUCCESSFUL_HANDLER),
                (
                    "range",
                    "world_effects_knowledge",
                    UNTRANSCRIBED_WORLD_KNOWLEDGE,
                ),
                (
                    "range",
                    "state_transitions_knowledge",
                    UNTRANSCRIBED_TRANSITION_KNOWLEDGE,
                ),
                (
                    "range",
                    "completion_knowledge",
                    UNTRANSCRIBED_COMPLETION_KNOWLEDGE,
                ),
                (
                    "range",
                    "result_stability_knowledge",
                    UNTRANSCRIBED_STABILITY_KNOWLEDGE,
                ),
                (
                    "range",
                    "__unrenderable",
                    "the shipped `string range` declares its value-transfer \
                     `semantics` (the direct string-range route) and folds \
                     through that route in `const_fold_versioned` beside \
                     `const_fold`; the port transcribes neither, so both \
                     stay on the unrenderable list. Every field the port \
                     does carry matches",
                ),
            ],
            subcommand_subset: &["length", "is", "map", "range"],
        }],
    },
];

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design/spec-dsl-examples")
        .canonicalize()
        .expect("the spec-dsl-examples directory")
}

/// One field that did not match, rendered for the report.
struct Diff {
    key: String,
    ported: String,
    shipped: String,
}

fn short(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 220 {
        let head: String = text.chars().take(200).collect();
        format!("{head}… ({} bytes)", text.len())
    } else {
        text
    }
}

fn compare_keys(
    ported: &Value,
    shipped: &Value,
    keys: impl Iterator<Item = &'static str>,
    prefix: &str,
    out: &mut Vec<Diff>,
) {
    for key in keys {
        let a = ported.get(key).unwrap_or(&Value::Null);
        let b = shipped.get(key).unwrap_or(&Value::Null);
        if a != b {
            out.push(Diff {
                key: format!("{prefix}{key}"),
                ported: short(a),
                shipped: short(b),
            });
        }
    }
}

fn subcommand<'a>(draft: &'a Value, name: &str) -> Option<&'a Value> {
    draft
        .get("subcommands")?
        .as_array()?
        .iter()
        .find(|sub| sub.get("name").and_then(Value::as_str) == Some(name))
}

/// Load every port and report, per command, which draft fields differ.
#[test]
#[allow(clippy::too_many_lines)]
fn every_port_loads_and_matches_its_shipped_spec() {
    crate::install_surfaces();
    let dir = examples_dir();
    let mut report = String::new();
    let mut failures = 0usize;

    for port in PORTS {
        let source = std::fs::read_to_string(dir.join(port.file))
            .unwrap_or_else(|e| panic!("reading {}: {e}", port.file));
        let pack = spectcl::evaluate_pack(&source);

        let _ = writeln!(
            report,
            "\n=== {} — pack `{}` v{} ({} command(s), {} notice(s))",
            port.file,
            pack.name,
            pack.dsl_version,
            pack.commands.len(),
            pack.notices.len()
        );
        for notice in &pack.notices {
            let _ = writeln!(report, "    notice: {notice}");
        }

        assert_eq!(
            pack.commands.len(),
            port.commands.len(),
            "{} declared {} commands, expected {}",
            port.file,
            pack.commands.len(),
            port.commands.len()
        );

        for expected in port.commands {
            let loaded = pack
                .command(expected.name)
                .unwrap_or_else(|| panic!("{} declares no `{}`", port.file, expected.name));
            // Seeded through the *same* `from_command_spec` the browser uses
            // for a shipped spec, which is what makes the comparison below
            // meaningful — both sides are drafts built by one code path.
            let ported = Value::Object(draft::from_command_spec(loaded.spec));
            let shipped = load_command(expected.name, expected.dialect)
                .unwrap_or_else(|| panic!("no shipped `{}`", expected.name));

            let mut diffs: Vec<Diff> = Vec::new();
            let skip_subcommands = !expected.subcommand_subset.is_empty();
            compare_keys(
                &ported,
                &shipped,
                schema::COMMAND_FIELDS
                    .iter()
                    .map(|field| field.key)
                    .filter(|key| !(skip_subcommands && *key == "subcommands")),
                "",
                &mut diffs,
            );
            compare_keys(
                &ported,
                &shipped,
                std::iter::once(tcl_spec_studio::draft::UNRENDERABLE_KEY),
                "",
                &mut diffs,
            );

            for name in expected.subcommand_subset {
                let a = subcommand(&ported, name)
                    .unwrap_or_else(|| panic!("`{}` ports no subcommand `{name}`", expected.name));
                let b = subcommand(&shipped, name)
                    .unwrap_or_else(|| panic!("shipped `{}` has no `{name}`", expected.name));
                compare_keys(
                    a,
                    b,
                    schema::SUBCOMMAND_FIELDS.iter().map(|field| field.key),
                    &format!("subcommands[{name}]."),
                    &mut diffs,
                );
                compare_keys(
                    a,
                    b,
                    std::iter::once(tcl_spec_studio::draft::UNRENDERABLE_KEY),
                    &format!("subcommands[{name}]."),
                    &mut diffs,
                );
            }

            let allowed: BTreeSet<String> = expected
                .unequal
                .iter()
                .map(|(key, _)| (*key).to_owned())
                .chain(
                    expected
                        .unequal_subcommand
                        .iter()
                        .map(|(sub, key, _)| format!("subcommands[{sub}].{key}")),
                )
                .collect();

            let _ = writeln!(
                report,
                "  {} @ {}: {} differing field(s)",
                expected.name,
                expected.dialect,
                diffs.len()
            );
            for diff in &diffs {
                let documented = allowed.contains(&diff.key);
                let reason = expected
                    .unequal
                    .iter()
                    .find(|(key, _)| *key == diff.key)
                    .map(|(_, why)| *why)
                    .or_else(|| {
                        expected
                            .unequal_subcommand
                            .iter()
                            .find(|(sub, key, _)| format!("subcommands[{sub}].{key}") == diff.key)
                            .map(|(_, _, why)| *why)
                    })
                    .unwrap_or("UNDOCUMENTED");
                if !documented {
                    failures += 1;
                }
                let _ = writeln!(
                    report,
                    "    {} {}\n        ported : {}\n        shipped: {}\n        reason : {reason}",
                    if documented { "[documented]" } else { "[FAIL]" },
                    diff.key,
                    diff.ported,
                    diff.shipped,
                );
            }

            for (key, why) in expected.unequal {
                if !diffs.iter().any(|d| d.key == *key) {
                    let _ = writeln!(
                        report,
                        "    [stale] `{key}` is documented as unequal ({why}) but now matches"
                    );
                }
            }
        }
    }

    println!("{report}");
    assert_eq!(failures, 0, "undocumented draft differences:\n{report}");
}

/// A pack whose vocabulary this server does not know still loads: the unknown
/// words drop with a notice and everything around them survives.
#[test]
fn unknown_vocabulary_drops_with_a_notice_rather_than_failing() {
    crate::install_surfaces();
    let pack = spectcl::evaluate_pack(
        r"
        speclib probe 1.0 {
            pragma something
            command demo {
                arity 1..2
                traits {BYTE_COMPILED NOT_A_REAL_TRAIT}
                dialects {all-tcl not-a-dialect}
                unheard_of_property 3
                option -flag -detail {A flag.} -not-a-flag 1
            }
        }
        ",
    );
    let demo = pack.command("demo").expect("the command still loads");
    assert_eq!(demo.spec.arity.min, 1);
    assert_eq!(demo.spec.arity.max, 2);
    assert_eq!(demo.spec.options.len(), 1);
    assert!(
        demo.spec
            .traits
            .contains(tcl_registry::traits::Traits::BYTE_COMPILED)
    );
    let messages: Vec<String> = pack.notices.iter().map(ToString::to_string).collect();
    let joined = messages.join("\n");
    for expected in [
        "pragma",
        "NOT_A_REAL_TRAIT",
        "not-a-dialect",
        "unheard_of_property",
        "-not-a-flag",
    ] {
        assert!(
            joined.contains(expected),
            "expected a notice mentioning `{expected}`, got:\n{joined}"
        );
    }
}

/// Every hook a pack declares is carried as text with its family's declared
/// metadata, and is installed as that family's abstention until the sandbox
/// lands.
#[test]
fn hook_bodies_are_carried_as_text_with_their_family_metadata() {
    crate::install_surfaces();
    let source = std::fs::read_to_string(examples_dir().join("return.tclspec")).expect("return");
    let pack = spectcl::evaluate_pack(&source);
    let command = pack.command("return").expect("return");

    let fields: Vec<&str> = command.hooks.iter().map(|hook| hook.field).collect();
    assert!(fields.contains(&"arg_role_resolver"));
    assert!(fields.contains(&"context_gate"));
    assert!(fields.contains(&"options.arity_hook"));

    let arity_hook = command
        .hooks
        .iter()
        .find(|hook| hook.field == "options.arity_hook")
        .expect("the option-arity hook");
    assert_eq!(arity_hook.family, spectcl::HookFamily::OptionArity);
    assert_eq!(arity_hook.family.verbs(), &["consume"]);
    assert_eq!(arity_hook.family.silence(), "consume one word");
    // Normative: the option-arity hook and the two fold families run only on
    // an all-literal call.
    assert!(arity_hook.family.requires_all_literal());
    match &arity_hook.source {
        // `..`: this assertion is about the *body* the row carried. A hook
        // source grows fields (declared inputs, and whatever the hook host
        // needs next); naming them here would make every such addition a
        // failing test with nothing to say.
        spectcl::HookSource::Body { params, body, .. } => {
            assert_eq!(params, &["words".to_owned(), "ctx".to_owned()]);
            assert!(body.contains("option-value-start"));
            assert!(body.contains("consume 0 -invalid {missing value for -errorstack}"));
        }
        other => panic!("expected a Tcl body, got {other:?}"),
    }

    // Silence keeps a security finding alive; that is the one family whose
    // abstention is not "no opinion".
    assert_eq!(
        spectcl::HookFamily::TaintSinkGate.silence(),
        "the sink applies"
    );
}

/// A derivation keyword is an explicit opt-in, never an implicit consequence
/// of declaring the data it reads.
#[test]
fn derivations_are_recorded_as_derivations() {
    crate::install_surfaces();
    for (file, command, field, keyword) in [
        (
            "oo-class.tclspec",
            "oo::class",
            "arg_role_resolver",
            "from-manufacturers",
        ),
        ("if.tclspec", "if", "clause_shape_check", "clause_grammar"),
    ] {
        let source = std::fs::read_to_string(examples_dir().join(file)).expect(file);
        let pack = spectcl::evaluate_pack(&source);
        let loaded = pack.command(command).expect(command);
        let hook = loaded
            .hooks
            .iter()
            .find(|hook| hook.field == field)
            .unwrap_or_else(|| panic!("{command} declares no {field}"));
        assert_eq!(
            hook.source,
            spectcl::HookSource::Derived {
                keyword: keyword.to_owned()
            }
        );
    }
}

/// Brace-quoted prose is every byte between the braces: the loader never
/// reflows, dedents, or joins, because the gate compares the loaded field
/// with the compiled `&'static str` byte for byte.
#[test]
fn braced_prose_survives_byte_for_byte() {
    crate::install_surfaces();
    let source = std::fs::read_to_string(examples_dir().join("return.tclspec")).expect("return");
    let pack = spectcl::evaluate_pack(&source);
    let hover = pack
        .command("return")
        .expect("return")
        .spec
        .hover
        .expect("a hover");
    // One `example` block, not three rows — the shipped `examples` string
    // separates its examples with a *blank* line, and repeated `example` rows
    // join with a single newline.
    assert!(hover.examples.contains("\n\n# Re-throw a caught error"));
    assert!(hover.examples.starts_with("proc safeDiv {a b} {"));
    assert!(!hover.examples.ends_with('\n'));
}

/// Every call shape `if_.rs`'s own tests and the design memo's matrix name,
/// plus the two subtle rows the memo says prove where keywords match.
const IF_CORPUS: &[&str] = &[
    "",
    "1",
    "1 a",
    "1 then",
    "1 then a",
    "1 a else b",
    "1 a else",
    "a x elseif b y else z",
    "1 a b c",
    "else a",
    "else {a}",
    "1 a elseif",
    "1 a elseif b",
    "1 a elseif b then",
    "1 a elseif else b",
    "1 a elseif b y",
    "1 a {b} {c}",
    "1 then a elseif 2 then b else c",
];

/// Call shapes for `foreach`'s binder groups: the well-formed ones and the
/// off-by-one shapes whose body is still the last word.
const FOREACH_CORPUS: &[&str] = &[
    "",
    "x",
    "x l",
    "x l b",
    "x l y b",
    "x l y m b",
    "{k v} $d {puts $k}",
    "a $l1 b $l2 body extra",
];

/// Every shipped command or subcommand carrying a clause grammar, with the
/// dialect it is visible in and call shapes to walk.
const SHIPPED_GRAMMARS: &[(&str, &str, &[&str])] = &[
    ("if", "tcl9.1", IF_CORPUS),
    (
        "try",
        "tcl9.1",
        &[
            "b",
            "b on ok r h",
            "b trap {POSIX ENOENT} {} h",
            "b on error {m o} - on break {} h finally f",
            "b on x y",
            "b foo on e m h",
        ],
    ),
    ("catch", "tcl9.1", &["", "s", "s r", "s r o", "s r o x"]),
    (
        "for",
        "tcl9.1",
        &["a", "a b", "a b c", "a b c d", "a b c d e"],
    ),
    ("while", "tcl9.1", &["", "1", "1 b", "1 b c"]),
    ("foreach", "tcl9.1", FOREACH_CORPUS),
    ("lmap", "tcl9.1", FOREACH_CORPUS),
    (
        "dict",
        "tcl9.1",
        &[
            "for {k v} $d body",
            "map {k v} $d body",
            "update d k v body",
            "update d k1 v1 k2 v2 body",
            "update d body",
        ],
    ),
    ("array", "tcl9.1", &["for {k v} a body", "for {k v} a"]),
];

/// **Derivation is a proof obligation, not a shorthand.**
///
/// `if.tclspec` and `foreach.tclspec` replace hook functions with a
/// `clause_grammar` block. Each port's grammar must *be* the shipped one, and
/// walk the command's call shapes — roles, clauses *and* the reported defect —
/// exactly as the shipped grammar does. Beyond the ports, every shipped
/// grammar-carrying command is rendered to `SpecTcl` and loaded back, and its
/// grammar (and every subcommand's) must come back unchanged.
#[test]
fn the_clause_grammar_derivation_agrees_with_the_shipped_walk() {
    crate::install_surfaces();
    for (file, name, corpus) in [
        ("if.tclspec", "if", IF_CORPUS),
        ("foreach.tclspec", "foreach", FOREACH_CORPUS),
    ] {
        let source = std::fs::read_to_string(examples_dir().join(file)).expect(file);
        let pack = spectcl::evaluate_pack(&source);
        let ported = pack.command(name).expect(name);
        let grammar = ported
            .clause_grammar
            .unwrap_or_else(|| panic!("{file} declares a clause_grammar"));
        assert_eq!(
            ported.spec.clause_grammar.map(std::ptr::from_ref),
            Some(std::ptr::from_ref(grammar)),
            "{file}: the spec carries the declared grammar"
        );
        let shipped = tcl_spec_studio::environment::store_for_dialect("tcl9.1")
            .get(name)
            .unwrap_or_else(|| panic!("shipped {name}"));
        let shipped_grammar = shipped
            .clause_grammar
            .unwrap_or_else(|| panic!("shipped {name} declares a clause grammar"));
        assert_eq!(
            grammar, shipped_grammar,
            "{file}'s grammar is the shipped one"
        );
        for call in corpus {
            let words: Vec<&str> = call.split_whitespace().collect();
            assert_eq!(
                grammar.walk(&words, ported.spec.repeated_args),
                shipped_grammar.walk(&words, shipped.repeated_args),
                "the walk disagrees for `{name} {call}`"
            );
        }
    }

    for (name, dialect, corpus) in SHIPPED_GRAMMARS {
        let shipped = tcl_spec_studio::environment::store_for_dialect(dialect)
            .get(name)
            .unwrap_or_else(|| panic!("shipped {name}"));
        let draft = load_command(name, dialect).expect("a draft of the shipped spec");
        let text = tcl_spec_studio::render_spectcl::render_pack(
            &[draft.as_object().expect("a draft object").clone()],
            dialect,
        );
        let pack = spectcl::evaluate_pack(&text);
        let reloaded = pack
            .command(name)
            .unwrap_or_else(|| panic!("`{name}` reloads from:\n{text}"));
        assert_eq!(
            reloaded.spec.clause_grammar, shipped.clause_grammar,
            "`{name}`'s grammar survives the round trip:\n{text}"
        );
        for sub in shipped.subcommands {
            let back = reloaded
                .spec
                .subcommands
                .iter()
                .find(|found| found.name == sub.name)
                .unwrap_or_else(|| panic!("`{name} {}` reloads", sub.name));
            assert_eq!(
                back.clause_grammar, sub.clause_grammar,
                "`{name} {}`'s grammar survives the round trip",
                sub.name
            );
        }
        for call in *corpus {
            let words: Vec<&str> = call.split_whitespace().collect();
            let walk = |spec: &tcl_registry::spec::CommandSpec| match spec
                .subcommands
                .iter()
                .find(|sub| words.first() == Some(&sub.name))
            {
                Some(sub) => sub.clause_plan(&words[1..], None),
                None => spec.clause_plan(&words, None),
            };
            assert_eq!(
                walk(reloaded.spec),
                walk(shipped),
                "the reloaded walk disagrees for `{name} {call}`"
            );
        }
    }
}

/// The sharpest derivation claim in the design: `oo::class`'s resolver reads
/// `TCLOO_GRAMMAR.manufacturers`, while the port declares
/// `TCLOO_ROOT_CLASS_MANUFACTURERS`-shaped rows. The two are *different*
/// tables that agree on every keyword and body index today, which makes the
/// derivation correct now and not correct by construction.
///
/// So the loader must **diff them**, and a future divergence must fail here
/// rather than pass silently.
#[test]
fn the_manufacturer_derivation_agrees_with_the_shipped_resolver() {
    crate::install_surfaces();
    let source = std::fs::read_to_string(examples_dir().join("oo-class.tclspec")).expect("oo");
    let pack = spectcl::evaluate_pack(&source);
    let ported = pack.command("oo::class").expect("oo::class");

    // 1. The two tables agree on every keyword and body index. Visibility is
    //    deliberately *not* compared: that is exactly where they differ.
    let shipped_grammar = tcl_registry::definer::tcloo_grammar().unwrap();
    for method in ported.spec.manufacturer_methods {
        let counterpart = shipped_grammar
            .manufacturer(method.keyword)
            .unwrap_or_else(|| panic!("TCLOO_GRAMMAR has no `{}`", method.keyword));
        assert_eq!(
            method.definition_body_at, counterpart.definition_body_at,
            "`{}` disagrees on where the definition body is",
            method.keyword
        );
    }
    assert_eq!(
        ported.spec.manufacturer_methods.len(),
        shipped_grammar.manufacturers.len(),
        "the pack's rows and TCLOO_GRAMMAR no longer cover the same keywords"
    );

    // 2. The derivation reproduces the shipped resolver's answer, call for
    //    call — including the bounds-checked cases that emit nothing.
    let shipped = tcl_spec_studio::environment::store_for_dialect("tcl9.1")
        .get("oo::class")
        .expect("shipped oo::class");
    let shipped_roles = shipped
        .arg_role_resolver
        .expect("oo::class's role resolver");
    for call in [
        "",
        "create",
        "create Fruit",
        "create Fruit {method eat {} {}}",
        "new",
        "new {method eat {} {}}",
        "createWithNamespace",
        "createWithNamespace Fruit ::ns",
        "createWithNamespace Fruit ::ns {method eat {} {}}",
        "destroy",
        "notAManufacturer Fruit body",
    ] {
        let words: Vec<&str> = call.split_whitespace().collect();
        assert_eq!(
            spectcl::roles_from_manufacturers(ported.spec, &words),
            shipped_roles(&words),
            "`oo::class {call}` disagrees"
        );
    }
}

/// The pack-declared `state_transitions … resolver from-frame-effect` claim
/// rests on `upvar`'s own `frame_effect`, so the port must at least carry that
/// descriptor across unchanged.
#[test]
fn upvar_carries_its_frame_effect_verbatim() {
    crate::install_surfaces();
    let source = std::fs::read_to_string(examples_dir().join("upvar.tclspec")).expect("upvar");
    let pack = spectcl::evaluate_pack(&source);
    let ported = pack.command("upvar").expect("upvar");
    let shipped = tcl_spec_studio::environment::store_for_dialect("tcl9.1")
        .get("upvar")
        .expect("shipped upvar");
    assert_eq!(ported.spec.frame_effect, shipped.frame_effect);
}

/// The option-effect descriptor's own round-trip fixture (the design page's
/// `command subst { … }` example, `docs/design/compiler/registry-consumer-contracts.md`
/// § *Options with semantic effects*): the ported pack's two option-effect
/// families and six `-effect` / `-family` option rows answer the same
/// substitution kinds as the shipped spec does, over `option_effect.rs`'s
/// own `subst` corpus (`tp_no_switches_runs_every_substitution` and its
/// siblings).
#[test]
fn the_subst_port_answers_the_same_kinds_as_the_shipped_spec() {
    crate::install_surfaces();
    let source = std::fs::read_to_string(examples_dir().join("subst.tclspec")).expect("subst");
    let pack = spectcl::evaluate_pack(&source);
    assert!(
        pack.notices.is_empty(),
        "the subst port should load without a notice: {:#?}",
        pack.notices
    );
    let ported = pack.command("subst").expect("subst").spec;
    let shipped = tcl_spec_studio::environment::store_for_dialect("tcl9.1")
        .get("subst")
        .expect("shipped subst");

    let kinds_of = |spec: &tcl_registry::CommandSpec, args: &[&str]| {
        tcl_registry::option_effect::substitution_kinds(
            spec.options,
            spec.option_effect_families,
            tcl_registry::InvocationArguments::literals(args),
            spec.reserved_trailing_words,
            None,
        )
    };
    for args in [
        &["hello $name"][..],
        &["-novariables", "hello $name"][..],
        &["-nocommands", "hello $name"][..],
        &["-nocommands", "-nocommands", "-novariables", "x"][..],
        &["-variables", "hello $name"][..],
        &["-backslashes", "-commands", "x"][..],
        &["-novariables", "-commands", "x"][..],
        &["-no", "x"][..],
        &["-novar", "x"][..],
    ] {
        assert_eq!(
            kinds_of(ported, args),
            kinds_of(shipped, args),
            "the ported and shipped `subst` disagree on {args:?}"
        );
    }
}

/// A `member` row states what the member declares: a row without an
/// `-effect`, or with one the vocabulary cannot read, is dropped with a
/// notice rather than guessed at, and the rest of the grammar still loads
/// (negative). An unwritten `callable` slot is positioned by the row's roles.
#[test]
fn a_member_row_without_an_effect_is_dropped_with_a_notice() {
    use tcl_registry::definer::{CallableRole, MemberEffect, MemberReceiver};
    crate::install_surfaces();
    let source = r"speclib probe 2.1 {
command probe::class {
    arity 2
    arg 1 -role Body
    definition_body {
        family TclOo
        member method -roles {0 Name 1 ParamList 2 Body}
        member helper -roles {0 Name 1 ParamList 2 Body} \
            -effect {callable -receiver instance -role method}
        member ghost -roles {0 Body} -effect {callable -receiver nowhere -role method}
    }
}
}
";
    let pack = spectcl::evaluate_pack(source);
    let messages: Vec<&str> = pack
        .notices
        .iter()
        .map(|notice| notice.message.as_str())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("member `method` has no `-effect`; row dropped")),
        "{messages:#?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("unreadable member effect")),
        "{messages:#?}"
    );
    let grammar = pack
        .command("probe::class")
        .expect("the command loads")
        .spec
        .definition_body
        .expect("the grammar loads");
    let keywords: Vec<&str> = grammar
        .members
        .iter()
        .map(|member| member.keyword)
        .collect();
    assert_eq!(keywords, ["helper"]);
    assert_eq!(
        grammar.members[0].effect,
        MemberEffect::Callable {
            receiver: MemberReceiver::Instance,
            role: CallableRole::Method,
            name_slot: Some(0),
            params_slot: Some(1),
            body_slot: Some(2),
        }
    );
}

/// `snit-type.tclspec` spells `SNIT_GRAMMAR` out inline rather than naming it,
/// which is the whole reason `definition_body` stopped being reference-only.
/// The draft records the field as un-round-trippable either way, so this
/// compares the **descriptor the loader built** against the shipped constant,
/// field for field — the only way the port's "complete" claim is checkable.
#[test]
fn the_inline_snit_grammar_matches_the_shipped_constant() {
    crate::install_surfaces();
    let source = std::fs::read_to_string(examples_dir().join("snit-type.tclspec")).expect("snit");
    let pack = spectcl::evaluate_pack(&source);
    let built = pack
        .command("snit::type")
        .expect("snit::type")
        .spec
        .definition_body
        .expect("the inline definition_body");
    let shipped = tcl_registry::definer::named_grammar("snit").expect("installed Snit grammar");

    // The port's own claim, spelled out so a silently-empty grammar cannot
    // pass the field comparisons below by matching nothing against nothing.
    assert_eq!(built.members.len(), 15, "member rows");
    assert_eq!(
        built.builtin_object_methods.len(),
        6,
        "built-in object methods"
    );
    assert_eq!(built.member_body_commands.len(), 1, "member-body commands");
    assert_eq!(built.manufacturers.len(), 1, "manufacturer rows");

    assert_eq!(
        format!("{:?}", built.family),
        format!("{:?}", shipped.family)
    );
    assert_eq!(built.implicit_vars, shipped.implicit_vars);
    assert_eq!(built.implicit_receiver_vars, shipped.implicit_receiver_vars);
    assert_eq!(
        built.member_body_namespace_path,
        shipped.member_body_namespace_path
    );
    assert_eq!(built.builtin_type_methods, shipped.builtin_type_methods);
    assert_eq!(
        built.builtin_terminating_methods,
        shipped.builtin_terminating_methods
    );
    assert_eq!(built.bare_word_construction, shipped.bare_word_construction);
    assert_eq!(
        built.dynamic_method_dispatch,
        shipped.dynamic_method_dispatch
    );
    assert_eq!(
        built.unknown_dispatch_method,
        shipped.unknown_dispatch_method
    );
    assert_eq!(
        built.property_accessor_methods,
        shipped.property_accessor_methods
    );
    assert_eq!(
        format!("{:?}", built.members),
        format!("{:?}", shipped.members),
        "member rows"
    );
    assert_eq!(
        format!("{:?}", built.builtin_object_methods),
        format!("{:?}", shipped.builtin_object_methods),
        "built-in object methods"
    );
    assert_eq!(
        format!("{:?}", built.member_body_commands),
        format!("{:?}", shipped.member_body_commands),
        "member-body commands"
    );
    assert_eq!(
        format!("{:?}", built.manufacturers),
        format!("{:?}", shipped.manufacturers),
        "manufacturer rows"
    );

    // The one function pointer in the grammar, read as data: an exact-word set
    // plus a prefix set. Compared by behaviour, since a pointer has none.
    let built_hint = built.bare_word_construction_hint.expect("a hint");
    let shipped_hint = shipped.bare_word_construction_hint.expect("a hint");
    for word in ["%AUTO%", ".w", ".", "auto", "%auto%", "x.y", ""] {
        assert_eq!(
            built_hint(word),
            shipped_hint(word),
            "the bare-word construction hint disagrees on {word:?}"
        );
    }
}

#[test]
fn implicit_receiver_roles_round_trip_without_becoming_all_implicit_variables() {
    use tcl_lib_itcl::ITCL_GRAMMAR;
    use tcl_registry::definer::DefinitionBodyGrammar;
    const GRAMMAR: DefinitionBodyGrammar = DefinitionBodyGrammar {
        implicit_vars: &["receiver", "options"],
        implicit_receiver_vars: &["receiver", "hidden"],
        ..ITCL_GRAMMAR
    };
    crate::install_surfaces();
    let spec = tcl_registry::CommandSpec {
        name: "source_class",
        definition_body: Some(&GRAMMAR),
        ..tcl_registry::CommandSpec::DEFAULT
    };
    let seeded = draft::from_command_spec(&spec);
    let rust = tcl_spec_studio::render_rs::render(&seeded);
    assert!(rust.contains("implicit_receiver_vars:"));
    let text = tcl_spec_studio::render_spectcl::render_pack(&[seeded], "receiver_roles");
    let pack = spectcl::evaluate_pack(&text);
    let reloaded = &pack
        .command("source_class")
        .expect("retained descriptor")
        .spec;
    let grammar = reloaded
        .definition_body
        .expect("authored definition grammar");
    assert_eq!(
        grammar.implicit_receiver_vars,
        GRAMMAR.implicit_receiver_vars
    );
    assert!(grammar.is_implicit_receiver_variable("receiver"));
    for name in ["options", "hidden", "self", "this"] {
        assert!(!grammar.is_implicit_receiver_variable(name));
    }
    assert!(reloaded.native_compilation.is_none());
    assert!(reloaded.successful_handler.is_none());
}
