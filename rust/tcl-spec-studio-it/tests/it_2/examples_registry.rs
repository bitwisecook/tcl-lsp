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

//! Every worked example in the field reference shows what the registry really
//! declares: the commands each example annotates carry the trait, role, taint
//! colour or side effect the example is about, in the Tcl releases it names.

use tcl_registry::arg_role::ArgRole;
use tcl_registry::documentation::DocumentationExample;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::taint::TaintColourAtom;
use tcl_registry::traits::Trait;
use tcl_spec_studio::examples::{catalogue_example, field_example};

/// The words of the command that starts at `text`, ending where an
/// unmatched `]` or `}` closes the enclosing substitution or body.
fn carrier_command_words(text: &str) -> Vec<String> {
    let mut depth = 0usize;
    let mut end = text.len();
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'[' | b'{' => depth += 1,
            b']' | b'}' if depth == 0 => {
                end = index;
                break;
            }
            b']' | b'}' => depth -= 1,
            _ => {}
        }
    }
    let command = &text[..end];
    let config = tcl_lexer::LexerConfig::default();
    tcl_syntax::event_handler::script_commands(command, config)
        .into_iter()
        .next()
        .map_or_else(Vec::new, |parsed| {
            parsed
                .words
                .iter()
                .map(|tokens| {
                    let start = tokens.first().map_or(0, |t| t.span.start()) as usize;
                    let stop = tokens.last().map_or(0, |t| t.span.end()) as usize;
                    command[start..stop.min(command.len())].to_owned()
                })
                .collect()
        })
}

/// Tcl 8.4 to 9.1 (each with the same Tk release provided), `f5-irules`,
/// `sslictcl`, and the unprojected catalogue.
fn audit_registries() -> Vec<std::sync::Arc<tcl_registry::CommandRegistry>> {
    let releases = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];
    releases
        .iter()
        .map(|release| {
            let profile = tcl_dialect::DialectProfile::find(release).expect("Tcl release");
            let mut registry =
                tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
            registry.insert_ambient_package("Tk", &release[3..]);
            std::sync::Arc::new(registry)
        })
        .chain(
            ["f5-irules", "f5-iapps", "f5-tmsh", "sslictcl"]
                .iter()
                .map(|dialect| {
                    std::sync::Arc::new(
                        tcl_registry::CommandRegistry::build_default().project_for_profile(
                            tcl_dialect::DialectProfile::find(dialect).expect("dialect"),
                        ),
                    )
                }),
        )
        .chain(["jim", "spectcl"].iter().map(|dialect| {
            std::sync::Arc::clone(
                tcl_registry::model::ingress::static_context_for(dialect).commands(),
            )
        }))
        .chain(std::iter::once(std::sync::Arc::new(
            tcl_registry::CommandRegistry::build_default(),
        )))
        .collect()
}

/// Every command an example runs: each line's first command and each
/// command substitution, as `(head, args)`.
fn example_commands(code: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for line in code.lines() {
        let starts = std::iter::once(line.len() - line.trim_start().len())
            .chain(line.match_indices('[').map(|(index, _)| index + 1))
            .chain(line.match_indices("{ ").map(|(index, _)| index + 2));
        for start in starts {
            let mut words = carrier_command_words(&line[start..]);
            if !words.is_empty() {
                let head = words.remove(0);
                out.push((head, words));
            }
        }
    }
    out
}

/// The command each annotation's needle starts, as `(head, args)`.
fn annotated_commands(example: &DocumentationExample) -> Vec<(String, Vec<String>)> {
    example
        .annotations
        .iter()
        .filter_map(|annotation| {
            let line = example.code.lines().nth(annotation.line)?;
            let start = line.find(annotation.needle)?;
            let text = line[start..].strip_prefix('[').unwrap_or(&line[start..]);
            let mut words = carrier_command_words(text);
            (!words.is_empty()).then(|| {
                let head = words.remove(0);
                (head, words)
            })
        })
        .collect()
}

/// Every side-effect target's worked example annotates at least one
/// command that declares an effect on that target, under at least one
/// of [`audit_registries`].
#[test]
fn every_side_effect_example_annotates_a_command_declaring_that_target() {
    crate::install_surfaces();
    let registries = audit_registries();
    let declares = |effects: &[tcl_registry::side_effects::SideEffect], target| {
        effects.iter().any(|effect| effect.target == target)
    };
    let declared_anywhere = |target| {
        registries.iter().any(|registry| {
            registry.command_names().any(|name| {
                registry.get(name).is_some_and(|spec| {
                    declares(spec.side_effects.lower_bound(), target)
                        || spec
                            .subcommands
                            .iter()
                            .any(|sub| declares(sub.side_effects.lower_bound(), target))
                        || spec.object_class.is_some_and(|class| {
                            class
                                .instance_methods
                                .iter()
                                .any(|method| declares(method.side_effects.lower_bound(), target))
                        })
                })
            })
        })
    };
    let mut errors = Vec::new();
    for &target in SideEffectTarget::ALL {
        let example = target.example();
        let commands = annotated_commands(&example);
        if !declared_anywhere(target) {
            // Pack-only vocabulary must not be pinned on a shipped command.
            if let Some((head, _)) = commands.iter().find(|(head, _)| {
                registries
                    .iter()
                    .any(|registry| registry.get(head).is_some())
            }) {
                errors.push(format!(
                    "{}: pack-only, yet annotates `{head}`",
                    target.name()
                ));
            }
            continue;
        }
        let found = commands.iter().any(|(head, args)| {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let class = example.code.lines().find_map(|earlier| {
                let mut words = earlier.split_whitespace();
                let class = words.next()?;
                (words.next() == Some(head.as_str())).then_some(class)
            });
            registries.iter().any(|registry| {
                let facts = match (registry.get(head), class) {
                    (Some(spec), _) => {
                        let sub = args.first().and_then(|word| spec.resolve_subcommand(word));
                        if declares(spec.side_effects.lower_bound(), target)
                            || sub
                                .is_some_and(|sub| declares(sub.side_effects.lower_bound(), target))
                        {
                            return true;
                        }
                        registry.resolve_invocation(head, &args, None)
                    }
                    (None, Some(class)) => {
                        registry.resolve_instance_invocation(class, head, &args, None)
                    }
                    (None, None) => None,
                };
                facts.is_some_and(|invocation| {
                    declares(&invocation.facts().effects.legacy().side_effects, target)
                })
            })
        });
        if !found {
            errors.push(format!(
                "{}: {}",
                target.name(),
                example.code.replace('\n', "; ")
            ));
        }
    }
    assert!(
        errors.is_empty(),
        "side-effect examples with no annotated command declaring the target:\n{}",
        errors.join("\n")
    );
}

/// Every taint colour's worked example shows what really produces it.
///
/// A registry colour must sit on an annotated command, as the colour its
/// result is sourced with, a transform it adds, or the colour its sink
/// accepts; `TAINTED` may also come from a `TAINT_SOURCE` command. Two
/// colours are derived by the compiler's taint pass itself, and their
/// examples must annotate the construct it reads: a literal non-dash
/// prefix (`leading_literal_prefix_char`) and a `string match` branch
/// guard (`compute_branch_guard_map`). A colour no shipped spec produces
/// is shown on a pack's own `mypkg::` command.
#[test]
fn every_taint_colour_example_annotates_what_produces_it() {
    const ANALYSER_DERIVED: &[(&str, &str)] = &[
        ("NON_DASH_PREFIXED", "value:$user"),
        ("PATH_BOUNDED", "string match"),
    ];
    crate::install_surfaces();
    let registries = audit_registries();
    let produces = |spec: &tcl_registry::CommandSpec,
                    sub: Option<&tcl_registry::spec::SubCommand>,
                    colour: tcl_registry::TaintColour| {
        [
            spec.taint_source,
            spec.taint_transform,
            spec.taint_sink_safe_colour,
            sub.and_then(|sub| sub.taint_transform),
        ]
        .into_iter()
        .flatten()
        .any(|declared| declared.contains(colour))
    };
    let shipped = |colour| {
        registries.iter().any(|registry| {
            registry.command_names().any(|name| {
                registry.get(name).is_some_and(|spec| {
                    produces(spec, None, colour)
                        || spec
                            .subcommands
                            .iter()
                            .any(|sub| produces(spec, Some(sub), colour))
                })
            })
        })
    };
    let mut errors = Vec::new();
    for atom in TaintColourAtom::ALL {
        let colour = atom.colour();
        let example = atom.example();
        if let Some((_, needle)) = ANALYSER_DERIVED
            .iter()
            .find(|(name, _)| *name == atom.name())
        {
            if !example
                .annotations
                .iter()
                .any(|annotation| annotation.needle.contains(needle))
            {
                errors.push(format!("{}: does not annotate `{needle}`", atom.name()));
            }
            continue;
        }
        let commands = annotated_commands(&example);
        if !shipped(colour) {
            if !commands.iter().any(|(head, _)| head.starts_with("mypkg::")) {
                errors.push(format!(
                    "{}: no shipped producer, so show a pack command",
                    atom.name()
                ));
            }
            continue;
        }
        let found = commands.iter().any(|(head, args)| {
            registries.iter().any(|registry| {
                let Some(spec) = registry.get(head) else {
                    return false;
                };
                let sub = args.first().and_then(|word| spec.resolve_subcommand(word));
                produces(spec, sub, colour)
                    || (atom.name() == "TAINTED"
                        && spec.traits.contains(tcl_registry::Traits::TAINT_SOURCE))
            })
        });
        if !found {
            errors.push(format!(
                "{}: {}",
                atom.name(),
                example.code.replace('\n', "; ")
            ));
        }
    }
    assert!(
        errors.is_empty(),
        "taint-colour examples that misstate their producer:\n{}",
        errors.join("\n")
    );
}

/// Every argument role's worked example annotates a command that can
/// assign that role: statically, through its resolver's declared roles,
/// through an option's value, or in its resolved invocation.
#[test]
fn every_arg_role_example_annotates_a_command_assigning_it() {
    crate::install_surfaces();
    let registries = audit_registries();
    let assigns = |spec: &tcl_registry::CommandSpec, role: ArgRole| {
        let options = spec.options.iter().any(|option| {
            option.value_role() == Some(role) || option.value_also_role() == Some(role)
        });
        spec.arg_roles.iter().any(|(_, held)| *held == role)
            || spec.arg_role_resolver_roles.contains(&role)
            || options
            || spec.subcommands.iter().any(|sub| {
                sub.arg_roles.iter().any(|(_, held)| *held == role)
                    || sub.arg_role_resolver_roles.contains(&role)
                    || sub
                        .options
                        .iter()
                        .any(|option| option.value_role() == Some(role))
            })
    };
    let shipped = |role| {
        registries.iter().any(|registry| {
            registry
                .command_names()
                .any(|name| registry.get(name).is_some_and(|spec| assigns(spec, role)))
        })
    };
    let mut errors = Vec::new();
    for &role in ArgRole::ALL {
        let example = role.example();
        let commands = example_commands(example.code);
        // Structural roles come from the command's tables, not its role
        // rows: a declared subcommand name, and a declared `--` option.
        let structural = match role {
            ArgRole::Subcommand => example.carrier.is_some_and(|carrier| {
                commands.iter().any(|(head, _)| {
                    registries.iter().any(|registry| {
                        registry
                            .get(head)
                            .is_some_and(|spec| spec.resolve_subcommand(carrier.needle).is_some())
                    })
                })
            }),
            ArgRole::OptionTerminator => commands.iter().any(|(head, _)| {
                registries.iter().any(|registry| {
                    registry
                        .get(head)
                        .is_some_and(|spec| spec.options.iter().any(|option| option.name == "--"))
                })
            }),
            _ => false,
        };
        if structural {
            continue;
        }
        let found = commands.iter().any(|(head, args)| {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            registries.iter().any(|registry| {
                registry.get(head).is_some_and(|spec| assigns(spec, role))
                    || registry
                        .resolve_invocation(head, &args, None)
                        .is_some_and(|invocation| {
                            invocation
                                .facts()
                                .arg_roles
                                .iter()
                                .chain(&invocation.authored_source_argument_roles().0)
                                .any(|(_, held)| *held == role)
                        })
            })
        });
        if !found && !shipped(role) {
            // Pack-only vocabulary must not be pinned on a shipped command.
            if let Some((head, _)) = commands.iter().find(|(head, _)| {
                head != "set"
                    && registries
                        .iter()
                        .any(|registry| registry.get(head).is_some())
            }) {
                errors.push(format!("{role:?}: pack-only, yet shown on `{head}`"));
            }
            continue;
        }
        if !found {
            errors.push(format!("{role:?}: {}", example.code.replace('\n', "; ")));
        }
    }
    assert!(
        errors.is_empty(),
        "argument-role examples with no annotated command assigning the role:\n{}",
        errors.join("\n")
    );
}

/// Every trait example's carrier resolves, under at least one Tcl
/// release from 8.4 to 9.1 (with Tk of the same release ambient), to an
/// invocation whose registry facts contain that trait.
#[test]
fn every_trait_carrier_resolves_to_an_invocation_with_that_trait() {
    crate::install_surfaces();
    let registries = audit_registries();

    let mut errors = Vec::new();
    for &item in Trait::ALL {
        let example = item.example();
        let Some(carrier) = example.carrier else {
            continue;
        };
        let line = example
            .code
            .lines()
            .nth(carrier.line)
            .expect("carrier line");
        let start = line.find(carrier.needle).expect("carrier needle");
        let words = carrier_command_words(&line[start..]);
        let Some((head, args)) = words.split_first() else {
            errors.push(format!(
                "{}: no command at `{}`",
                item.name(),
                carrier.needle
            ));
            continue;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let flag = tcl_registry::Traits::of(&[item]);
        let declared = |registry: &tcl_registry::CommandRegistry| {
            let spec = registry.get(head)?;
            let sub = args.first().and_then(|word| spec.resolve_subcommand(word));
            Some(
                spec.traits
                    .union(sub.map_or_else(tcl_registry::Traits::empty, |sub| sub.traits)),
            )
        };
        if registries
            .iter()
            .all(|registry| registry.get(head).is_none())
        {
            // A widget path carries an instance-method trait: resolve the
            // method through the class whose constructor created that
            // path on an earlier line. Any other head must be registered.
            let class = example.code.lines().take(carrier.line).find_map(|earlier| {
                let mut words = earlier.split_whitespace();
                let class = words.next()?;
                (words.next() == Some(head.as_str())).then_some(class)
            });
            let instance_carries = class.is_some_and(|class| {
                registries.iter().any(|registry| {
                    registry
                        .resolve_instance_invocation(class, head, &args, None)
                        .is_some_and(|invocation| invocation.facts().traits.contains(flag))
                })
            });
            if !instance_carries {
                errors.push(format!(
                    "{}: `{head}` is neither registered nor an instance whose class method carries the trait",
                    item.name()
                ));
            }
            continue;
        }
        let holds_trait = registries.iter().any(|registry| {
            declared(registry).is_some_and(|traits| traits.contains(flag))
                || registry
                    .resolve_invocation(head, &args, None)
                    .is_some_and(|invocation| invocation.facts().traits.contains(flag))
        });
        if !holds_trait {
            errors.push(format!("{}: `{head} {}`", item.name(), args.join(" ")));
        }
    }
    assert!(
        errors.is_empty(),
        "trait carriers whose resolved invocation lacks the trait:\n{}",
        errors.join("\n")
    );
}

/// The note of an annotation on a field or catalogue example: the label the
/// example carries after its subject.
fn note(annotation: &serde_json::Value) -> &str {
    let label = annotation["label"].as_str().expect("annotation label");
    label
        .split_once(" \u{2014} ")
        .map_or(label, |(_, note)| note)
}

/// The annotations of a field's example, as `(line, needle, note)`.
fn field_focuses(key: &str) -> Vec<(usize, String, String)> {
    let example = field_example(key, "subject").unwrap_or_else(|| panic!("example for {key}"));
    example["annotations"]
        .as_array()
        .expect("annotations")
        .iter()
        .map(|annotation| {
            (
                usize::try_from(annotation["line"].as_u64().expect("line")).unwrap(),
                annotation["needle"].as_str().expect("needle").to_owned(),
                note(annotation).to_owned(),
            )
        })
        .collect()
}

/// The geometry examples state what each manager's registry descriptor
/// declares, in every Tk release from 8.4 to 9.1. `tkGrid.c`,
/// `tkPack.c` and `tkPlace.c` agree: only `grid` has `remove`, and only
/// `pack` and `grid` claim their container (Tk 8.6 onwards checks it).
#[test]
fn geometry_examples_match_the_manager_descriptors() {
    use tcl_registry::tk_geometry::TkGeometryContainerPolicy;

    crate::install_surfaces();
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        let profile = tcl_dialect::TclVersion::profile_name_for(release)
            .and_then(tcl_dialect::DialectProfile::find)
            .expect("Tcl release");
        let mut registry =
            tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
        registry.insert_ambient_package("Tk", release);
        let manager = |name: &str| {
            registry
                .get(name)
                .and_then(|spec| spec.tk_geometry)
                .unwrap_or_else(|| panic!("Tk {release} {name} geometry"))
        };
        for key in [
            "tk_geometry",
            "container_policy",
            "container_option",
            "direct_form",
            "placement_subcommand",
            "release_subcommands",
        ] {
            let example = field_example(key, "subject").expect("geometry example");
            let code = example["code"].as_str().expect("code");
            for (line, needle, note) in field_focuses(key) {
                let line = code.lines().nth(line).expect("line");
                let mut words = line.split_whitespace();
                let Some(head) = words.next() else { continue };
                let Some(spec) = registry.get(head).and_then(|spec| spec.tk_geometry) else {
                    continue;
                };
                let word = needle.split_whitespace().next().unwrap_or_default();
                if word.starts_with('-') {
                    assert_eq!(spec.container_option, Some(word), "Tk {release} {key}");
                } else if !word.starts_with('.') && word != head {
                    assert!(
                        spec.placement_subcommand == Some(word)
                            || spec.release_subcommands.contains(&word),
                        "Tk {release} {key}: `{head} {word}` is neither a placement nor a release subcommand"
                    );
                }
                if note.contains("Exclusive") {
                    assert_eq!(spec.container_policy, TkGeometryContainerPolicy::Exclusive);
                }
                if note.starts_with("Independent") {
                    assert_eq!(
                        spec.container_policy,
                        TkGeometryContainerPolicy::Independent
                    );
                }
            }
        }
        assert!(manager("grid").release_subcommands.contains(&"remove"));
        assert!(!manager("pack").release_subcommands.contains(&"remove"));
        assert_eq!(
            manager("place").container_policy,
            TkGeometryContainerPolicy::Independent
        );
    }
}

/// The `traits` field example must put `CSE_CANDIDATE` on a command whose
/// own `traits` field declares it, and that command is pure, which the
/// optimiser needs before it reuses a result: `llength`'s C closes its
/// four purity domains on Tcl 8.4 to 9.1 (issue #1712).
#[test]
fn traits_field_cse_arrow_sits_on_a_command_declaring_the_trait() {
    use tcl_dialect::model::{Family, SurfaceQuery};

    crate::install_surfaces();
    let example = catalogue_example("traits", "subject").expect("traits example");
    let pure = example["annotations"]
        .as_array()
        .expect("annotations")
        .iter()
        .find(|annotation| note(annotation).starts_with("CSE_CANDIDATE:"))
        .expect("no annotation labelled CSE_CANDIDATE:");
    let head = pure["needle"]
        .as_str()
        .expect("needle")
        .trim_start_matches('[')
        .split_whitespace()
        .next()
        .expect("carrier head");
    let registry = tcl_registry::CommandRegistry::build_default();
    let spec = registry.get(head).expect("registered carrier");
    assert!(
        spec.traits.contains(tcl_registry::Traits::CSE_CANDIDATE),
        "{head}"
    );
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        let resolved = registry
            .resolve_invocation(
                head,
                &["$items"],
                Some(SurfaceQuery::core(Family::Tcl, release)),
            )
            .unwrap_or_else(|| panic!("Tcl {release} resolves {head}"));
        assert!(
            resolved.facts().is_cse_pure(),
            "Tcl {release} {head} is pure"
        );
    }
    assert!(
        !note(pure).contains("fold"),
        "a call with a variable argument is not folded"
    );
}

/// `switch -integer` is in the option table of Tcl 9.1's `tclCmdMZ.c`
/// only; 8.4, 8.5, 8.6 and 9.0 reject it. The example that uses it must
/// say which release it describes.
#[test]
fn numeric_coercion_example_names_the_release_with_switch_integer() {
    use tcl_dialect::model::{Family, SurfaceQuery};

    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let switch = registry.get("switch").expect("switch");
    for (release, present) in [
        ("8.4", false),
        ("8.5", false),
        ("8.6", false),
        ("9.0", false),
        ("9.1", true),
    ] {
        assert_eq!(
            switch
                .find_option(
                    "-integer",
                    Some(SurfaceQuery::core(Family::Tcl, release)),
                    None
                )
                .is_some(),
            present,
            "Tcl {release} switch -integer"
        );
    }
    let (_, _, note) = field_focuses("taint_numeric_coercion")
        .into_iter()
        .find(|(_, needle, _)| needle == "-integer")
        .expect("-integer arrow");
    assert!(note.contains("9.1"), "{note}");
}

/// The `definitionBody` picker lists the grammars the installed surfaces
/// register, so the studio's own unit test of every variant's example reads
/// the catalogues without it. Each of its variants takes the catalogue's
/// example, which that unit test validates: the same code and arrows, each
/// arrow labelled.
#[test]
fn definition_body_variants_take_the_catalogue_example() {
    crate::install_surfaces();
    let catalogues = tcl_spec_studio::schema::catalogues();
    let variants = catalogues["definitionBody"]
        .as_array()
        .expect("the definitionBody picker");
    let keys: Vec<&str> = variants
        .iter()
        .map(|variant| variant["key"].as_str().expect("key"))
        .collect();
    let shipped: Vec<&str> = tcl_spectcl::shipped_definition_bodies()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(keys, shipped);
    let (title, _) =
        tcl_spec_studio::help::catalogue_help("definitionBody").expect("catalogue help");
    let catalogue = catalogue_example("definitionBody", title).expect("catalogue example");
    let arrows = |example: &serde_json::Value| -> Vec<(serde_json::Value, serde_json::Value)> {
        example["annotations"]
            .as_array()
            .expect("annotations")
            .iter()
            .map(|arrow| (arrow["line"].clone(), arrow["needle"].clone()))
            .collect()
    };
    for (key, variant) in keys.iter().zip(variants) {
        let doc = variant["doc"].as_str().expect("doc");
        let example = tcl_spec_studio::examples::variant_example("definitionBody", key, doc)
            .unwrap_or_else(|| panic!("no example for definitionBody/{key}"));
        assert_eq!(example["code"], catalogue["code"], "{key}");
        assert_eq!(arrows(&example), arrows(&catalogue), "{key}");
        assert!(
            example["annotations"]
                .as_array()
                .expect("annotations")
                .iter()
                .all(|arrow| arrow["label"]
                    .as_str()
                    .is_some_and(|label| !label.is_empty())),
            "{key} has an empty arrow label"
        );
    }
}
