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

#[cfg(test)]
mod tests {
    use tcl_registry::{arity::ArityWindow, prelude::*};

    fn spec() -> &'static tcl_registry::spec::CommandSpec {
        static SPEC: std::sync::OnceLock<tcl_registry::spec::CommandSpec> =
            std::sync::OnceLock::new();
        SPEC.get_or_init(|| {
            tcl_lib_tk::tk_command_specs()
                .into_iter()
                .find(|s| s.name == "ttk::treeview")
                .unwrap()
        })
    }

    fn sub(name: &str) -> &'static SubCommand {
        spec()
            .subcommands
            .iter()
            .find(|sub| sub.name == name)
            .unwrap_or_else(|| panic!("missing treeview subcommand {name}"))
    }

    fn option<'a>(options: &'a [OptionSpec], name: &str) -> &'a OptionSpec {
        options
            .iter()
            .find(|option| option.name == name)
            .unwrap_or_else(|| panic!("missing treeview option {name}"))
    }

    fn arity_at(sub: &SubCommand, version: &str) -> Arity {
        ArityWindow::select(sub.arity_windows, Some(version)).map_or(sub.arity, |w| w.arity)
    }

    #[test]
    fn treeview_options_follow_the_tk_90_and_91_surface() {
        for name in ["-selecttype", "-striped", "-titlecolumns", "-titleitems"] {
            let option = option(spec().options, name);
            assert!(!option.available_for_version(Some("8.6")), "{name}");
            assert!(option.available_for_version(Some("9.0")), "{name}");
        }
        for name in ["-headingheight", "-rowheight"] {
            let option = option(spec().options, name);
            assert!(!option.available_for_version(Some("9.0")), "{name}");
            assert!(option.available_for_version(Some("9.1")), "{name}");
        }

        let OptionValue::Takes(select_mode) = option(spec().options, "-selectmode").value else {
            panic!("-selectmode takes an enumerated value")
        };
        assert!(select_mode.closed);
        let values = select_mode.values;
        assert_eq!(
            values.iter().map(|value| value.value).collect::<Vec<_>>(),
            ["none", "single", "browse", "extended", "multiple"]
        );
        for name in ["single", "multiple"] {
            let value = values.iter().find(|value| value.value == name).unwrap();
            assert!(!value.available_for_version(Some("9.0")), "{name}");
            assert!(value.available_for_version(Some("9.1")), "{name}");
        }

        assert!(option(sub("column").options, "-id").available_for_version(Some("8.6")));
        let separator = option(sub("column").options, "-separator");
        assert!(!separator.available_for_version(Some("8.6")));
        assert!(separator.available_for_version(Some("9.0")));

        for name in ["-height", "-hidden", "-imageanchor"] {
            let option = option(sub("item").options, name);
            assert!(!option.available_for_version(Some("8.6")), "{name}");
            assert!(option.available_for_version(Some("9.0")), "{name}");
        }
        for name in ["-id", "state"] {
            let option = option(sub("item").options, name);
            assert!(!option.available_for_version(Some("9.0")), "{name}");
            assert!(option.available_for_version(Some("9.1")), "{name}");
        }
        assert!(option(sub("heading").options, "state").available_for_version(Some("8.6")));
    }

    #[test]
    fn treeview_subcommands_and_versioned_signatures_match_tk() {
        assert_eq!(spec().subcommands.len(), 48);
        // `TreeviewCommands` lists `drag` from Tk 8.5.19 and `drop` from
        // 8.6.18 (generic/ttk/ttkTreeview.c), not from 9.0.
        for (name, first, before) in [("drag", "8.5", None), ("drop", "8.6", Some("8.5"))] {
            let sub = sub(name);
            for release in [first, "9.0", "9.1"] {
                assert!(sub.available_for_version(Some(release)), "{name} {release}");
            }
            if let Some(before) = before {
                assert!(!sub.available_for_version(Some(before)), "{name} {before}");
            }
        }
        for name in ["id", "identifier", "search", "sort"] {
            let sub = sub(name);
            assert!(!sub.available_for_version(Some("9.0")), "{name}");
            assert!(sub.available_for_version(Some("9.1")), "{name}");
        }

        let index = sub("index");
        assert!(arity_at(index, "9.0").accepts(1));
        assert!(!arity_at(index, "9.0").accepts(2));
        assert!(arity_at(index, "9.1").accepts(2));

        let see = sub("see");
        assert!(!arity_at(see, "9.0").accepts(2));
        assert!(arity_at(see, "9.1").accepts(2));

        let selection = sub("selection");
        assert!(!arity_at(selection, "9.0").accepts(5));
        assert!(arity_at(selection, "9.1").accepts(5));
        let cellselection = sub("cellselection");
        assert!(arity_at(cellselection, "9.0").accepts(3));
        assert!(!arity_at(cellselection, "9.0").accepts(4));
        assert!(arity_at(cellselection, "9.1").accepts(5));

        assert!(
            sub("set").arity.accepts(7),
            "set accepts repeated column/value pairs"
        );
        assert!(sub("set").arity.accepts(1), "set queries all values");
        assert!(sub("set").arity.accepts(2), "set queries one column");
        assert!(sub("set").arity.accepts(5), "set accepts two pairs");
        assert!(
            !sub("set").arity.accepts(4),
            "set rejects an incomplete second column/value pair"
        );
        assert!(
            !sub("delete").arity.accepts(2),
            "delete takes one item-list word"
        );
        assert_eq!(sub("drag").arity, Arity::exact(2));
        assert_eq!(sub("drop").arity, Arity::exact(0));
    }

    #[test]
    fn treeview_search_sort_and_tag_callbacks_are_structured() {
        let search = sub("search");
        assert_eq!(
            search
                .options
                .iter()
                .map(|option| option.name)
                .collect::<Vec<_>>(),
            [
                "-all",
                "-ascii",
                "-backwards",
                "-cell",
                "-columns",
                "-dictionary",
                "-exact",
                "-forwards",
                "-glob",
                "-hidden",
                "-integer",
                "-nocase",
                "-not",
                "-real",
                "-recurse",
                "-regexp",
                "-start",
                "-stop",
                "-unicode",
                "-wraparound",
            ]
        );

        let sort = sub("sort");
        let command = option(sort.options, "-command");
        let OptionValue::Takes(command) = command.value else {
            panic!("sort -command takes a command prefix")
        };
        assert_eq!(command.role, ArgRole::CommandPrefix);
        assert_eq!(command.appended_arity, AppendedArity::Exactly(2));
        assert!(sort.traits.contains(Traits::EVALUATES_CODE));
        assert!(sort.side_effects.lower_bound().iter().any(|effect| {
            effect.target == SideEffectTarget::Unknown && effect.reads && effect.writes
        }));
        let configure = sub("configure");
        assert!(configure.traits.is_empty());
        assert!(configure.subcommand_forms.iter().any(|form| {
            form.name == "set"
                && form
                    .traits
                    .is_some_and(|traits| traits.contains(Traits::CONFIGURES_INSTANCE_OPTIONS))
        }));

        let tag = sub("tag");
        assert_eq!(tag.body_kind, BodyKind::Structural);
        assert!(tag.traits.contains(Traits::DEFERS_BODY));
        assert_eq!(
            tag.sub_subcommands
                .iter()
                .map(|sub| sub.name)
                .collect::<Vec<_>>(),
            [
                "add",
                "bind",
                "cell",
                "configure",
                "delete",
                "has",
                "names",
                "remove"
            ]
        );
        let roles = tag.arg_role_resolver.unwrap()(&["bind", "warning", "<Button-1>", "puts %x"]);
        assert_eq!(roles, vec![(3, ArgRole::Body)]);
        assert_eq!(
            tag.arg_role_resolver.unwrap()(&["b", "warning", "<Button-1>", "puts %x"]),
            vec![(3, ArgRole::Body)],
            "unique-prefix tag bind is executable too"
        );
        assert_eq!(
            tag.arg_role_resolver.unwrap()(&["bind", "warning", "<Button-1>"]).len(),
            0
        );
        let scope = tag.option_scope(Some("configure"), None, Some("9.1"), spec().surface);
        assert_eq!(scope.sub_subcommand, Some("configure"));
        assert!(
            scope
                .options
                .iter()
                .any(|option| option.name == "-foreground")
        );
    }

    #[test]
    fn treeview_reads_and_mutations_have_explicit_semantics() {
        for name in [
            "cget", "bbox", "exists", "index", "search", "size", "visible",
        ] {
            let sub = sub(name);
            assert!(
                (!sub.mutator
                    && sub
                        .side_effects
                        .lower_bound()
                        .iter()
                        .all(|effect| !effect.writes)),
                "{name}"
            );
            assert!(!sub.side_effects.lower_bound().is_empty(), "{name}");
            assert!(
                sub.side_effects
                    .lower_bound()
                    .iter()
                    .any(|effect| effect.reads),
                "{name}"
            );
            assert!(
                !sub.side_effects
                    .lower_bound()
                    .iter()
                    .any(|effect| effect.writes),
                "{name}"
            );
            assert!(sub.return_type.is_some(), "{name}");
        }
        for name in ["insert", "move", "sort", "tag", "xview"] {
            let sub = sub(name);
            assert!(sub.mutator, "{name}");
            assert!(
                sub.side_effects
                    .lower_bound()
                    .iter()
                    .any(|effect| effect.writes),
                "{name}"
            );
            assert!(sub.return_type.is_some(), "{name}");
        }
        for name in [
            "configure",
            "selection",
            "cellselection",
            "focus",
            "cellfocus",
        ] {
            let sub = sub(name);
            assert!(!sub.mutator, "neutral parent row: {name}");
            assert!(
                sub.side_effects.lower_bound().is_empty(),
                "neutral parent row: {name}"
            );
            assert!(!sub.subcommand_forms.is_empty(), "form refinement: {name}");
        }
    }
}
