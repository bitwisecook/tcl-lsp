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

use tcl_diagnostics::analyser::AnalysisResult;

fn assert_foreign_factory_method_source_parent(
    source: &str,
    analysis: &AnalysisResult,
    headers: &[(
        u64,
        tcl_binding::registry_invocation::source_structure::OriginalProjectFactoryHeaders,
    )],
) {
    use tcl_binding::registry_invocation::source_structure::original_foreign_factory_bodies;
    let bodies = original_foreign_factory_bodies(source, analysis, 2, headers);
    let [body] = bodies.as_slice() else {
        panic!("unique foreign body");
    };
    let class = body.class_syntax().unwrap();
    let members = class.callable_syntax().unwrap();
    let [member] = members.as_slice() else {
        panic!("one written method");
    };
    assert_eq!(member.parent().body().caller_document(), 2);
    assert_eq!(member.parent().body().declaring_document(), 1);
    assert_eq!(member.name(), "go");
}

#[test]
fn foreign_factory_method_hover_keeps_the_source_parent() {
    use tcl_binding::registry_invocation::source_structure::OriginalProjectFactoryHeaders;
    use tcl_diagnostics::analyser::Analyser;
    super::super::install_surfaces();
    let library =
        Analyser::new().analyse("oo::class create Meta {superclass ::oo::class}", "tcl9.0");
    let header = OriginalProjectFactoryHeaders::capture(&library).unwrap();
    let source = "Meta create Made { method go {} {return 1} }";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    let caller_header = OriginalProjectFactoryHeaders::capture(&analysis).unwrap();
    let headers = [(1, header.clone()), (2, caller_header.clone())];
    assert_foreign_factory_method_source_parent(source, &analysis, &headers);
    let position = u32::try_from(source.find("go").unwrap()).unwrap();
    assert!(tcl_ide_assist::hover::may_have_foreign_factory_hover(
        source, 0, position, &analysis
    ));
    assert!(!tcl_ide_assist::hover::may_have_foreign_factory_hover(
        source, 0, 0, &analysis
    ));
    let hover = tcl_ide_assist::hover::conditional_foreign_factory_hover(
        source, 0, position, &analysis, 2, &headers,
    )
    .unwrap();
    assert!(hover.value.contains("Conditional source method of `Made`"));
    assert_eq!(
        tcl_ide_assist::hover::conditional_foreign_factory_hover(
            source,
            0,
            position,
            &analysis,
            2,
            &[
                (1, header.clone()),
                (3, header.clone()),
                (2, caller_header.clone())
            ]
        ),
        None
    );
    let blocker = Analyser::new().analyse("proc Meta args {}", "tcl9.0");
    let blocker = OriginalProjectFactoryHeaders::capture(&blocker).unwrap();
    assert_eq!(
        tcl_ide_assist::hover::conditional_foreign_factory_hover(
            source,
            0,
            position,
            &analysis,
            2,
            &[
                (1, header.clone()),
                (3, blocker),
                (2, caller_header.clone())
            ]
        ),
        None
    );
    for blocked in [
        "interp alias {} Meta {} other; Meta create Made {method go {} {}}",
        "proc Meta args {}; Meta create Made {method go {} {}}",
        // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
        "set ::auto_index(unknown_effect) {source lib.tcl}; unknown_effect; Meta create Made {method go {} {}}",
        "Meta create [set name] {method go {} {}}",
        "Meta create {*}$args",
    ] {
        let blocked_analysis = Analyser::new().analyse(blocked, "tcl9.0");
        let blocked_header = OriginalProjectFactoryHeaders::capture(&blocked_analysis)
            .unwrap_or_else(|| caller_header.clone());
        let position = u32::try_from(blocked.find("go").unwrap_or(0)).unwrap();
        assert_eq!(
            tcl_ide_assist::hover::conditional_foreign_factory_hover(
                blocked,
                0,
                position,
                &blocked_analysis,
                2,
                &[(1, header.clone()), (2, blocked_header)]
            ),
            None,
            "{blocked}"
        );
    }
    assert_eq!(
        tcl_ide_assist::hover::conditional_foreign_factory_hover(
            &format!("{source} "),
            0,
            position,
            &analysis,
            2,
            &headers
        ),
        None
    );
}

#[test]
fn foreign_factory_hover_uses_the_manufacturer_selected_body_ordinal() {
    use tcl_binding::registry_invocation::source_structure::OriginalProjectFactoryHeaders;
    use tcl_diagnostics::analyser::Analyser;
    super::super::install_surfaces();
    let producer = concat!(
        "oo::class create Meta {superclass oo::class; ",
        "self method create {name extra body} {next $name $body}}",
    );
    let library = Analyser::new().analyse(producer, "tcl9.0");
    let source = "Meta create Made ignored {method go {} {return 1}}";
    let caller = Analyser::new().analyse(source, "tcl9.0");
    let headers = [
        (1, OriginalProjectFactoryHeaders::capture(&library).unwrap()),
        (2, OriginalProjectFactoryHeaders::capture(&caller).unwrap()),
    ];
    let position = u32::try_from(source.find("go").unwrap()).unwrap();
    let hover = tcl_ide_assist::hover::conditional_foreign_factory_hover(
        source, 0, position, &caller, 2, &headers,
    )
    .unwrap();
    assert!(hover.value.contains("Conditional source method of `Made`"));
}
