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

mod fileutil_traverse {
    use tcl_registry::prelude::*;

    fn spec() -> &'static CommandSpec {
        tcl_registry::installed()
            .specs_of("tcllib:fileutil::traverse")
            .iter()
            .copied()
            .find(|spec| spec.name == "fileutil::traverse")
            .unwrap()
    }

    /// The three callbacks' appended arities, from `traverse.tcl`'s own
    /// `linsert … end` call sites.
    #[test]
    fn the_callbacks_carry_their_measured_appended_arity() {
        tcl_catalogue::install().unwrap();
        let spec = spec();
        let arity = |name: &str| {
            spec.options
                .iter()
                .find(|option| option.name == name)
                .map(OptionSpec::value_appended_arity)
        };
        assert_eq!(arity("-filter"), Some(AppendedArity::Exactly(1)));
        assert_eq!(arity("-prefilter"), Some(AppendedArity::Exactly(1)));
        assert_eq!(arity("-errorcmd"), Some(AppendedArity::Exactly(2)));
    }

    /// `foreach` is a body-and-loop-variable method, and the class is
    /// reachable from the factory.
    #[test]
    fn the_object_class_carries_the_looping_method() {
        tcl_catalogue::install().unwrap();
        let spec = spec();
        let class = spec.object_class.expect("a traverser class");
        assert_eq!(spec.creates_instance_at, Some(0));
        let method = class.instance_method("foreach").expect("foreach");
        assert_eq!(
            method.arg_roles,
            &[(0, ArgRole::VarWrite), (1, ArgRole::Body)],
        );
        assert!(class.instance_method("files").is_some());
        assert!(class.instance_method("next").is_some());
    }
}

mod clay_define {
    use tcl_registry::{ArgRole, CommandRegistry};

    #[test]
    fn only_the_exact_script_form_supplies_class_header_roles() {
        tcl_catalogue::install().unwrap();
        let registry = CommandRegistry::build_default();
        let arguments = ["::Probe", "method connect {} {}"];
        let schema = registry
            .resolve_invocation("clay::define", &arguments, None)
            .unwrap();
        assert_eq!(
            schema.authored_source_argument_roles(),
            (vec![(0, ArgRole::Name), (1, ArgRole::Body)], true)
        );
        for arguments in [
            vec!["::Probe"],
            vec!["::Probe", "method", "connect", "{}", "{}"],
        ] {
            let schema = registry
                .resolve_invocation("clay::define", &arguments, None)
                .unwrap();
            assert_eq!(
                schema.authored_source_argument_roles().0,
                [] as [(u8, tcl_registry::arg_role::ArgRole); 0]
            );
        }
    }
}

mod data_structures {
    use tcl_registry::prelude::*;

    fn specs() -> impl Iterator<Item = &'static CommandSpec> {
        tcl_catalogue::SHIPPED
            .iter()
            .filter(|surface| surface.id.starts_with("tcllib:struct::"))
            .flat_map(|surface| surface.specs().iter().copied())
    }

    fn tree_class() -> &'static ObjectClassSpec {
        specs()
            .into_iter()
            .find(|spec| spec.name == "struct::tree")
            .and_then(|spec| spec.object_class)
            .expect("the struct::tree class")
    }

    /// The two walker interfaces coexist on one class, each
    /// carrying the lifecycle that says which `struct::tree` train it
    /// belongs to — the multi-train case as declaration data.
    #[test]
    fn both_walker_trains_are_declared_with_their_lifecycles() {
        tcl_catalogue::install().unwrap();
        let class = tree_class();
        let walk = class.instance_method("walk").expect("walk");
        let walkproc = class.instance_method("walkproc").expect("walkproc");

        // 2.x `walkproc` did not exist in the 1.2.3 train.
        assert_eq!(walkproc.lifecycle.introduced, Some("2.0"));
        assert_eq!(walkproc.lifecycle.retired, None);
        // …and it never accepted the 1.x `-command`.
        assert!(
            walkproc
                .options
                .iter()
                .all(|option| option.name != "-command"),
            "walkproc's WalkOptions accepts only -order/-type",
        );

        // 1.x `walk -command` was removed at 2.0, and appends nothing —
        // it is `string map`ped, not a prefix with runtime arguments.
        let command = walk
            .options
            .iter()
            .find(|option| option.name == "-command")
            .expect("walk -command");
        assert_eq!(command.lifecycle.retired, Some("2.0"));
        assert_eq!(command.lifecycle.introduced, None);
        assert_eq!(
            command.value_appended_arity(),
            AppendedArity::Exactly(0),
            "the %-substituted 1.x callback appends no words",
        );
        // The 2.x prefix twin does append three.
        assert_eq!(
            (walkproc.command_prefix_resolver.unwrap())(CommandPrefixArguments::literals(&[
                "root", "cb",
            ])),
            vec![(1, AppendedArity::Exactly(3))],
        );
    }

    /// `walk`'s body is the last word and its index moves with the option
    /// prefix, so it is resolved; the 1.x `-command` form has no trailing
    /// body at all and the resolver declines rather than guessing.
    #[test]
    fn the_walk_body_position_follows_the_option_prefix() {
        tcl_catalogue::install().unwrap();
        let roles = tree_class()
            .instance_method("walk")
            .unwrap()
            .arg_role_resolver
            .unwrap();
        assert_eq!(
            roles(&["root", "n", "body"]),
            vec![(1, ArgRole::VarWrite), (2, ArgRole::Body)],
        );
        assert_eq!(
            roles(&["root", "-order", "both", "n", "body"]),
            vec![(3, ArgRole::VarWrite), (4, ArgRole::Body)],
        );
        assert_eq!(
            roles(&["root", "-order", "pre", "-type", "bfs", "--", "n", "body"]),
            vec![(6, ArgRole::VarWrite), (7, ArgRole::Body)],
        );
        // The 1.x callback form: no trailing script, so no body role.
        assert_eq!(roles(&["root", "-command", "puts %n"]).len(), 0);
        // Truncated calls never invent a position.
        assert_eq!(roles(&["root"]).len(), 0);
        assert_eq!(roles(&["root", "n"]).len(), 0);
    }

    /// `::struct::tree::prune` is a real command on the `struct::tree`
    /// axis whose completion domain is exactly the library-defined code
    /// 5 — the producer half of E-R6, which the model *can* say.
    #[test]
    fn prune_declares_the_library_completion_code_and_its_train() {
        tcl_catalogue::install().unwrap();
        let prune = specs()
            .find(|spec| spec.name == "struct::tree::prune")
            .unwrap();
        assert_eq!(prune.owning_package(), Some("struct::tree"));
        assert_eq!(prune.lifecycle.introduced, Some("2.0"));
        assert_eq!(prune.arity, Arity::exact(0));
        let completion = prune.completion.stated().expect("a completion descriptor");
        assert_eq!(
            completion.codes,
            CompletionCodeDomain::Exact(&[CompletionCode::Other(5)]),
        );
        // The consumer half is *not* expressible, so no control-flow
        // trait may be claimed: `CONTINUES_LOOP` would make the CFG
        // builder lower a continue edge into any enclosing ordinary loop.
        assert!(
            !prune
                .traits
                .intersects(Traits::CONTINUES_LOOP | Traits::BREAKS_LOOP),
            "prune's code 5 is scoped to a walk body, and nothing can say so",
        );
    }

    /// `struct::graph`'s walker is identical in both trains, so its one
    /// descriptor is correct for each — verified against `graph1.tcl` and
    /// `graph_tcl.tcl`.
    #[test]
    fn the_graph_walker_has_no_cross_train_delta() {
        tcl_catalogue::install().unwrap();
        let class = specs()
            .into_iter()
            .find(|spec| spec.name == "struct::graph")
            .and_then(|spec| spec.object_class)
            .expect("the struct::graph class");
        let walk = class.instance_method("walk").expect("walk");
        let mut names: Vec<&str> = walk.options.iter().map(|option| option.name).collect();
        names.sort_unstable();
        assert_eq!(names, ["-command", "-dir", "-order", "-type"]);
        for option in walk.options {
            assert!(
                option.lifecycle.is_unspecified(),
                "{}: both graph trains carry it",
                option.name,
            );
        }
    }
}

mod clay_grammar {
    use tcl_registry::definer::{DefinitionMemberNamePurpose, MemberEffect};

    #[test]
    fn source_methods_do_not_supply_native_factory_or_transformed_body_authority() {
        tcl_catalogue::install().unwrap();
        let grammar = tcl_registry::installed()
            .specs_of("tcllib:clay")
            .iter()
            .find_map(|spec| spec.definition_body)
            .unwrap();
        let method = grammar.member("method").unwrap();
        assert_eq!(
            grammar.member_name_purpose(method),
            Some(DefinitionMemberNamePurpose::TclOoMethod)
        );
        assert!(grammar.command_installation().is_none());
        assert!(grammar.manufacturer("create").is_none());
        assert!(grammar.manufacturer("new").is_none());
        assert!(grammar.default_construction_lookup_dependencies().is_none());
        for name in [
            "constructor",
            "destructor",
            "Method",
            "Class_Method",
            "class_method",
            "Ensemble",
        ] {
            let member = grammar.member(name).unwrap();
            assert_eq!(member.effect, MemberEffect::Configuration);
            assert_eq!(member.arg_roles, []);
            assert!(grammar.source_special_member_kind(member).is_none());
            assert!(grammar.member_name_purpose(member).is_none());
        }
    }
}

mod oo_callback {

    use tcl_dialect::model::SpecSurface;
    use tcl_registry::prelude::*;

    /// The version dimension of `ticklecharts` idx 51: a bare
    /// `callback` in a method body is a genuine core command on 9.0+ and a
    /// genuinely unknown one on 8.6 (where `ticklecharts` supplies its own
    /// `proc ::oo::Helpers::callback` behind a `package vcompare` guard).
    /// Both facts are dialect data, not a branch in a consumer.
    #[test]
    fn callback_is_core_only_from_90() {
        crate::install_surfaces();
        assert_eq!(spec().surface, Some(SpecSurface::TCL90_PLUS));
        assert_eq!(mymethod_spec().surface, Some(SpecSurface::TCL90_PLUS));
        // No package gate on the core entries — 9.0 needs no `package
        // require` (tclsh 9.0.4: `info commands ::oo::Helpers::callback`
        // answers straight out of a bare interpreter).
        assert_eq!(spec().required_package, None);
        assert_eq!(mymethod_spec().required_package, None);
    }

    /// `mymethod` — and only `mymethod` — has an 8.6 route: Tcllib's
    /// `ooutil` defines `proc ::oo::Helpers::mymethod` (tcllib-2-0
    /// `modules/ooutil/ooutil.tcl:18`). `callback` is not among the procs
    /// that file installs, so no second entry may exist for it.
    #[test]
    fn only_mymethod_has_an_ooutil_86_route() {
        crate::install_surfaces();
        let ooutil = mymethod_spec_ooutil_86();
        assert_eq!(ooutil.surface, Some(SpecSurface::TCL86));
        assert_eq!(ooutil.required_package, Some("oo::util"));
        assert_eq!(ooutil.tcllib_package, Some("oo::util"));
    }

    /// Scope, not dispatch: both spellings resolve only where `::oo::Helpers`
    /// is on the namespace path *and* need a real method frame, and neither
    /// may claim a dispatch trait — they build a command prefix, they do not
    /// call anything (module doc has the tclsh 9.0.4 transcript).
    #[test]
    fn both_spellings_are_method_frame_scoped_and_never_dispatch() {
        crate::install_surfaces();
        for s in [spec(), mymethod_spec(), mymethod_spec_ooutil_86()] {
            assert!(
                s.traits.contains(Traits::TCLOO_METHOD_CONTEXT),
                "{}",
                s.name
            );
            assert!(
                s.traits.contains(Traits::TCLOO_REQUIRES_METHOD_FRAME),
                "{}",
                s.name
            );
            assert!(
                !s.traits.intersects(
                    Traits::TCLOO_SELF_DISPATCH
                        .union(Traits::TCLOO_NEXT_CHAIN)
                        .union(Traits::TCLOO_INTROSPECTION)
                        .union(Traits::TCLOO_BINDS_METHOD_ALIAS)
                ),
                "{} prepares a call, it does not make one",
                s.name
            );
        }
    }

    fn spec() -> &'static CommandSpec {
        super::oo_spec("tcl", "callback")
    }
    fn mymethod_spec() -> &'static CommandSpec {
        super::oo_spec("tcl", "mymethod")
    }
    fn mymethod_spec_ooutil_86() -> &'static CommandSpec {
        super::oo_spec("tcllib:oo::util", "mymethod")
    }
}

mod oo_classvariable {

    use tcl_dialect::model::SpecSurface;
    use tcl_registry::prelude::*;

    /// The version dimension: a bare `classvariable` in a method body is a
    /// genuine core command on 9.0+ with no `package require` needed
    /// (tclsh 9.0.4: `info commands ::oo::Helpers::classvariable` answers
    /// straight out of a bare interpreter).
    #[test]
    fn classvariable_is_core_only_from_90() {
        crate::install_surfaces();
        assert_eq!(spec().surface, Some(SpecSurface::TCL90_PLUS));
        assert_eq!(spec().required_package, None);
    }

    /// Tcllib's `ooutil` defines `proc ::oo::Helpers::classvariable`
    /// (tcllib-2-0 `modules/ooutil/ooutil.tcl:27`), so the 8.6/8.7 route
    /// must carry the package gate that makes a bare `classvariable`
    /// resolve only once the document says `package require oo::util`.
    #[test]
    fn classvariable_has_an_ooutil_86_route() {
        crate::install_surfaces();
        let ooutil = spec_ooutil_86();
        assert_eq!(ooutil.surface, Some(SpecSurface::TCL86));
        assert_eq!(ooutil.required_package, Some("oo::util"));
        assert_eq!(ooutil.tcllib_package, Some("oo::util"));
    }

    /// `classvariable` declares a cell in another frame, so
    /// both entries must carry the scope-alias fact every dataflow consumer
    /// keys off — without it a `classvariable Count; set Count 1` in one
    /// method drew W211 "set but never used" even though another method
    /// reads it (tclsh 9.0.4 runs that shape and answers 1).
    #[test]
    fn both_entries_create_a_scope_alias() {
        crate::install_surfaces();
        for s in [spec(), spec_ooutil_86()] {
            assert!(
                s.traits.contains(Traits::CREATES_SCOPE_ALIAS),
                "{} must declare its names as scope aliases",
                s.name
            );
        }
    }

    /// Unlike `variable name ?value?`, **every** word is a
    /// name, so the repeated layout strides by one — otherwise
    /// `classvariable a b` bound only `a` and `$b` drew a false W210.
    #[test]
    fn every_word_is_a_variable_name() {
        crate::install_surfaces();
        for s in [spec(), spec_ooutil_86()] {
            let layout = s
                .repeated_args
                .first()
                .unwrap_or_else(|| panic!("{} needs a repeated-name layout", s.name));
            assert_eq!(layout.role, ArgRole::VarWrite, "{}", s.name);
            assert_eq!(layout.start, 0, "{}", s.name);
            assert_eq!(layout.stride, 1, "{}", s.name);
        }
    }

    /// Scope, not dispatch: both entries resolve only where `::oo::Helpers`
    /// is on the namespace path *and* need a real method frame.
    #[test]
    fn both_entries_are_method_frame_scoped() {
        crate::install_surfaces();
        for s in [spec(), spec_ooutil_86()] {
            assert!(
                s.traits.contains(Traits::TCLOO_METHOD_CONTEXT),
                "{}",
                s.name
            );
            assert!(
                s.traits.contains(Traits::TCLOO_REQUIRES_METHOD_FRAME),
                "{}",
                s.name
            );
        }
    }

    fn spec() -> &'static CommandSpec {
        super::oo_spec("tcl", "classvariable")
    }
    fn spec_ooutil_86() -> &'static CommandSpec {
        super::oo_spec("tcllib:oo::util", "classvariable")
    }
}

mod oo_helpers {

    use tcl_dialect::model::SpecSurface;
    use tcl_registry::prelude::*;

    /// Each qualified spec inherits its bare twin's dialect **and package**
    /// gate, so `next` / `nextto` / `self` stay 8.6+, `callback` stays
    /// 9.0-only, and `link` / `mymethod` / `classvariable` each keep both
    /// of their entries — 9.0 core plus the 8.6/8.7 `ooutil` one —
    /// matching `info commands ::oo::Helpers::*` on both interpreters.
    ///
    /// Compared pairwise against `family()`'s own order rather than by
    /// name lookup, so the two `link` rows cannot alias onto each other.
    #[test]
    fn qualified_spelling_inherits_the_bare_dialect_and_package_gate() {
        crate::install_surfaces();
        let qualified: Vec<_> = qualified_specs().collect();
        assert_eq!(qualified.len(), 10);
        for spec in qualified {
            let bare_name = spec.name.strip_prefix("oo::Helpers::").unwrap();
            let provider = if spec.required_package.is_some() {
                "tcllib:oo::util"
            } else {
                "tcl"
            };
            let bare = super::oo_spec(provider, bare_name);
            assert_eq!(spec.surface, bare.surface, "{} dialects", spec.name);
            assert_eq!(
                spec.required_package, bare.required_package,
                "{} package",
                spec.name
            );
            assert_eq!(
                spec.tcllib_package, bare.tcllib_package,
                "{} Tcllib package",
                spec.name
            );
        }
    }

    /// tclsh 8.6.14 core has no `::oo::Helpers::link` at all, but Tcllib's
    /// `ooutil` installs one — so the qualified spelling needs the same
    /// two-entry treatment the bare word has, and the `ooutil` entry must
    /// keep the package gate that makes W120 fire without the
    /// `package require` and stay silent with it.
    #[test]
    fn qualified_link_has_both_a_core_90_and_an_ooutil_86_entry() {
        crate::install_surfaces();
        let links: Vec<&CommandSpec> = qualified_specs()
            .into_iter()
            .filter(|s| s.name == "oo::Helpers::link")
            .collect();
        assert_eq!(links.len(), 2, "one core 9.0 entry, one ooutil 8.6 entry");
        let core = links
            .iter()
            .find(|s| s.required_package.is_none())
            .expect("a core entry");
        assert_eq!(core.surface, Some(SpecSurface::TCL90_PLUS));
        let ooutil = links
            .iter()
            .find(|s| s.required_package == Some("oo::util"))
            .expect("an ooutil entry");
        assert_eq!(ooutil.surface, Some(SpecSurface::TCL86));
        assert_eq!(ooutil.tcllib_package, Some("oo::util"));
    }

    fn qualified_specs() -> impl Iterator<Item = &'static CommandSpec> {
        ["tcl", "tcllib:oo::util"]
            .into_iter()
            .flat_map(|id| tcl_registry::installed().specs_of(id).iter().copied())
            .filter(|spec| spec.name.starts_with("oo::Helpers::"))
    }
}

fn oo_spec(surface: &str, name: &str) -> &'static tcl_registry::CommandSpec {
    tcl_registry::installed()
        .specs_of(surface)
        .iter()
        .copied()
        .find(|spec| spec.name == name)
        .unwrap()
}
