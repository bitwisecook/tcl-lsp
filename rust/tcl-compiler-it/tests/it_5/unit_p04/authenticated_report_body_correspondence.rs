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

//! Moved from `tcl-compiler/src/analyser/authenticated_report/body_correspondence.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::*;
mod owner_controls {
    use std::sync::Arc;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::authenticated_report::body_correspondence::*;
    use tcl_compiler::analyser::*;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::compilation_unit::OriginalOptimiserPreparedUnit;
    use tcl_compiler::ir::MethodKind;
    use tcl_compiler::ir::Procedure;
    use tcl_compiler::ir::ProcedureBodyKind;
    use tcl_compiler::ir::ProcedureId;
    use tcl_core_types::ProcedureModuleId;
    use tcl_lexer::NativeWord;
    use tcl_lexer::Span;
    use tcl_names::command::CommandAllocationSite;
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_names::origin::ExecutedScriptSource;
    use tcl_names::origin::SourceOriginId;
    use tcl_names::origin::SourceOriginKind;
    use tcl_registry::CommandRegistry;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    fn actual() -> tcl_compiler::analyser::authenticated_report::AuthenticatedAnalysisReport {
        let report = Analyser::new().analyse_for_report(
            "namespace eval ::owned { proc retained {} { return VALUE } }",
            "tcl8.6",
        );
        assert!(report.current_capture().is_ok());
        assert!(!report.current_capture().unwrap().bodies.bodies.is_empty());
        report
    }

    #[cfg(any())] // P04-TODO
    fn allocated_empty() -> tcl_compiler::analyser::authenticated_report::AuthenticatedAnalysisReport
    {
        let source = r"proc fib {n} {
    if {$n < 2} { return $n }
    return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}]
}
proc empty {} {}
puts [fib 20]
";
        let report = Analyser::new().analyse_for_report(source, "tcl8.6");
        assert!(
            report.current_capture().is_ok(),
            "genuine allocated empty body"
        );
        report
    }

    #[cfg(any())] // P04-TODO
    fn allocated_empty_body(
        module: &tcl_compiler::ir::Module,
        registry: &tcl_registry::CommandRegistry,
    ) -> ReportBodyOwner {
        let (&id, _) = module
            .original_declaration_body_units
            .iter()
            .find(|(id, _)| {
                module
                    .body_units
                    .get(id)
                    .is_some_and(|body| body.span.is_empty())
            })
            .expect("actual allocated empty declaration");
        ReportBodyInventory::procedure(
            module,
            registry,
            id,
            module.body_units.get(&id).unwrap(),
            ReportBodyRole::Unit(ProcedureBodyKind::OriginalDeclaration),
        )
        .unwrap()
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn empty_allocated_body_requires_the_current_complete_source_card() {
        crate::install_surfaces();
        let left = allocated_empty();
        let right = allocated_empty();
        assert_eq!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Equal
        );
        let module = &left
            .current_capture()
            .unwrap()
            .bodies
            .prepared
            .unit()
            .ir_module;
        let registry = left.analysis.resolved_registry().unwrap();
        let body = allocated_empty_body(module, registry);
        let id = body.id;
        assert!(
            body.declaration_purpose == Some(ReportDeclarationPurpose::Allocated),
            "actual allocated declaration purpose"
        );
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(module, registry, id, &body)
                .is_some()
        );
        let mut missing = module.clone();
        missing.original_declaration_body_units.remove(&id);
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(&missing, registry, id, &body)
                .is_none()
        );
        let mut no_owner = module.clone();
        no_owner.retained_source_bindings = None;
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(&no_owner, registry, id, &body)
                .is_none()
        );
        let foreign = &right
            .current_capture()
            .unwrap()
            .bodies
            .prepared
            .unit()
            .ir_module;
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(foreign, registry, id, &body)
                .is_none()
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn empty_allocated_body_rejects_wrong_roles_geometry_and_duplicates() {
        crate::install_surfaces();
        let report = allocated_empty();
        let module = &report
            .current_capture()
            .unwrap()
            .bodies
            .prepared
            .unit()
            .ir_module;
        let registry = report.analysis.resolved_registry().unwrap();
        let body = allocated_empty_body(module, registry);
        let id = body.id;
        let mut wrong_role = allocated_empty_body(module, registry);
        wrong_role.role = ReportBodyRole::Unit(ProcedureBodyKind::Installed);
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(
                module,
                registry,
                id,
                &wrong_role
            )
            .is_none()
        );
        let mut wrong_purpose = allocated_empty_body(module, registry);
        wrong_purpose.declaration_purpose = Some(ReportDeclarationPurpose::Native);
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(
                module,
                registry,
                id,
                &wrong_purpose
            )
            .is_none()
        );
        let mut wrong_span = allocated_empty_body(module, registry);
        wrong_span.declaration = Span::empty(0);
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(
                module,
                registry,
                id,
                &wrong_span
            )
            .is_none()
        );
        let mut changed = module.clone();
        changed.body_units.get_mut(&id).unwrap().body_offset += 1;
        assert!(
            ReportBodyInventory::empty_allocated_declaration_body(
                &changed,
                registry,
                id,
                &allocated_empty_body(&changed, registry)
            )
            .is_none()
        );
        let mut out_of_range = allocated_empty_body(module, registry);
        out_of_range.declaration =
            Span::empty(u32::try_from(module.source.bytes().len() + 1).unwrap());
        assert!(
            ReportBodyInventory::push(&mut Vec::new(), module, registry, id, out_of_range)
                .is_none()
        );
        let mut bodies = Vec::new();
        assert!(
            ReportBodyInventory::push(
                &mut bodies,
                module,
                registry,
                id,
                allocated_empty_body(module, registry)
            )
            .is_some()
        );
        assert!(
            ReportBodyInventory::push(
                &mut bodies,
                module,
                registry,
                id,
                allocated_empty_body(module, registry)
            )
            .is_none()
        );
        assert_eq!(bodies.len(), 1);
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn empty_installed_body_requires_the_current_complete_source_card() {
        crate::install_surfaces();
        let source = "proc retained {} {}\nretained EXTRA";
        let left = Analyser::new().analyse_for_report(source, "tcl8.6");
        let right = Analyser::new().analyse_for_report(source, "tcl8.6");
        let capture = left
            .current_capture()
            .expect("genuine empty installed body");
        assert_eq!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Equal
        );
        let module = &capture.bodies.prepared.unit().ir_module;
        let registry = left.analysis.resolved_registry().unwrap();
        let (&id, _) = module.installed_procedure_body_units.iter().next().unwrap();
        let make = |module: &tcl_compiler::ir::Module| {
            ReportBodyInventory::procedure(
                module,
                registry,
                id,
                module.body_units.get(&id).unwrap(),
                ReportBodyRole::Unit(ProcedureBodyKind::Installed),
            )
            .unwrap()
        };
        let body = make(module);
        assert_eq!(body.declaration, Span::empty(18));
        assert!(body.declaration_purpose.is_none());
        assert!(ReportBodyInventory::empty_installed_body(module, registry, id, &body).is_some());
        let mut missing = module.clone();
        missing.installed_procedure_body_units.remove(&id);
        assert!(ReportBodyInventory::empty_installed_body(&missing, registry, id, &body).is_none());
        let mut changed = module.clone();
        changed.body_units.get_mut(&id).unwrap().body_offset += 1;
        assert!(
            ReportBodyInventory::empty_installed_body(&changed, registry, id, &make(&changed))
                .is_none()
        );
        let mut no_owner = module.clone();
        no_owner.retained_source_bindings = None;
        assert!(
            ReportBodyInventory::empty_installed_body(&no_owner, registry, id, &body).is_none()
        );
        let foreign = &right
            .current_capture()
            .unwrap()
            .bodies
            .prepared
            .unit()
            .ir_module;
        assert!(ReportBodyInventory::empty_installed_body(foreign, registry, id, &body).is_none());
        let mut wrong_role = make(module);
        wrong_role.role = ReportBodyRole::Unit(ProcedureBodyKind::OriginalDeclaration);
        assert!(
            ReportBodyInventory::empty_installed_body(module, registry, id, &wrong_role).is_none()
        );
        let mut wrong_purpose = make(module);
        wrong_purpose.declaration_purpose = Some(ReportDeclarationPurpose::Allocated);
        assert!(
            ReportBodyInventory::empty_installed_body(module, registry, id, &wrong_purpose)
                .is_none()
        );
        let mut wrong_span = make(module);
        wrong_span.declaration = Span::empty(0);
        assert!(
            ReportBodyInventory::empty_installed_body(module, registry, id, &wrong_span).is_none()
        );
        let mut out_of_range = make(module);
        out_of_range.declaration = Span::empty(u32::try_from(source.len() + 1).unwrap());
        assert!(
            ReportBodyInventory::push(&mut Vec::new(), module, registry, id, out_of_range)
                .is_none()
        );
        let mut bodies = Vec::new();
        assert!(
            ReportBodyInventory::push(&mut bodies, module, registry, id, make(module)).is_some()
        );
        assert!(
            ReportBodyInventory::push(&mut bodies, module, registry, id, make(module)).is_none()
        );
        assert_eq!(bodies.len(), 1);
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn actual_complete_body_inventory_is_total_and_role_sensitive() {
        crate::install_surfaces();
        let left = actual();
        let right = actual();
        let a = &left.current_capture().unwrap().bodies;
        let b = &right.current_capture().unwrap().bodies;
        let joined = ReportBodyCorrespondence::capture(a, b).expect("actual complete owners");
        assert_eq!(joined.pairs.len(), a.bodies.len());
        assert_eq!(joined.pairs.len(), b.bodies.len());
        assert!(joined.modules(a.module, b.module));
        for (a, b) in &joined.pairs {
            assert!(joined.bodies(*a, *b));
        }
    }

    #[cfg(any())] // P04-TODO
    fn assert_alias_body_field_changes_are_unavailable(
        left: &tcl_compiler::analyser::authenticated_report::AuthenticatedAnalysisReport,
        mut right: tcl_compiler::analyser::authenticated_report::AuthenticatedAnalysisReport,
        purpose: ReportDeclarationPurpose,
    ) {
        let index = right
            .capture
            .as_ref()
            .unwrap()
            .bodies
            .bodies
            .iter()
            .position(|body| body.declaration_purpose == Some(purpose))
            .expect("the genuine original declaration purpose remains present");
        let original_role = right.capture.as_ref().unwrap().bodies.bodies[index].role;
        right.capture.as_mut().unwrap().bodies.bodies[index].role =
            ReportBodyRole::Named(ProcedureBodyKind::Named);
        assert!(matches!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Unavailable(_)
        ));
        right.capture.as_mut().unwrap().bodies.bodies[index].role = original_role;
        let changed_purpose = match purpose {
            ReportDeclarationPurpose::Native => ReportDeclarationPurpose::Logical,
            ReportDeclarationPurpose::Logical => ReportDeclarationPurpose::Native,
            _ => panic!("this control requires its actual Native or Logical source purpose"),
        };
        right.capture.as_mut().unwrap().bodies.bodies[index].declaration_purpose =
            Some(changed_purpose);
        assert!(matches!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Unavailable(_)
        ));
        right.capture.as_mut().unwrap().bodies.bodies[index].declaration_purpose = Some(purpose);
        let original_extent = right.capture.as_ref().unwrap().bodies.bodies[index].declaration;
        assert!(original_extent.start() < original_extent.end());
        right.capture.as_mut().unwrap().bodies.bodies[index].declaration =
            Span::empty(original_extent.start());
        assert!(matches!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Unavailable(_)
        ));
        right.capture.as_mut().unwrap().bodies.bodies[index].declaration = original_extent;
        assert_eq!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Equal
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_aliases_keep_both_actual_roles_at_the_shared_declaration() {
        crate::install_surfaces();
        let source = include_str!("../../../../tcl-compiler/tests/data/name-consumers/aliases.tcl");
        let left = Analyser::new().analyse_for_report(source, "tcl8.6");
        let right = Analyser::new().analyse_for_report(source, "tcl8.6");
        let a = &left
            .current_capture()
            .expect("actual original alias diagnostics CU")
            .bodies;
        let b = &right
            .current_capture()
            .expect("independent original alias diagnostics CU")
            .bodies;
        let declaration = a
            .bodies
            .iter()
            .find(|body| {
                matches!(
                    body.role,
                    ReportBodyRole::Unit(ProcedureBodyKind::OriginalDeclaration)
                ) && body.declaration_purpose == Some(ReportDeclarationPurpose::Native)
                    && a.bodies.iter().any(|other| {
                        matches!(
                            other.role,
                            ReportBodyRole::Unit(ProcedureBodyKind::Installed)
                        ) && other.declaration_purpose.is_none()
                            && body.site.is_some()
                            && body.site == other.site
                    })
            })
            .expect("actual NativeSource declaration and Installed owners at one original site");
        assert_eq!(a.bodies.len(), 3);
        assert_eq!(b.bodies.len(), 3);
        assert_eq!(declaration.declaration, Span::new(227, 256));
        let other = a
            .bodies
            .iter()
            .find(|body| {
                body.site == declaration.site
                    && matches!(
                        body.role,
                        ReportBodyRole::Unit(ProcedureBodyKind::Installed)
                    )
            })
            .unwrap();
        assert_eq!(other.declaration, Span::new(241, 256));
        assert_ne!(declaration.declaration, other.declaration);
        let joined = a
            .bodies
            .iter()
            .filter(|body| body.site == declaration.site)
            .collect::<Vec<_>>();
        assert_eq!(
            joined.len(),
            2,
            "both original actual roles remain present, never deduplicated"
        );
        assert_ne!(joined[0].id, joined[1].id);
        let correspondence = ReportBodyCorrespondence::capture(a, b)
            .expect("complete unique actual owner correspondence");
        for row in joined {
            assert_eq!(
                correspondence
                    .pairs
                    .iter()
                    .filter(|(left, _)| *left == row.id)
                    .count(),
                1
            );
        }
        assert_eq!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Equal
        );
        assert_alias_body_field_changes_are_unavailable(
            &left,
            right,
            ReportDeclarationPurpose::Native,
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn supported_logical_alias_roles_keep_the_shared_declaration() {
        crate::install_surfaces();
        // Explicit Logical source analysis retains its own source-only roles.
        let source = "namespace eval ::owned {proc retained {} {return VALUE}}\ninterp alias {} ::pick {} ::owned::retained\npick";
        let left = Analyser::new().analyse_for_report(source, "tcl");
        let right = Analyser::new().analyse_for_report(source, "tcl");
        assert!(
            left.current_capture()
                .unwrap()
                .input
                .has_logical_source_name_context()
        );
        assert!(
            right
                .current_capture()
                .unwrap()
                .input
                .has_logical_source_name_context()
        );
        let a = &left
            .current_capture()
            .expect("actual original alias diagnostics CU")
            .bodies;
        let b = &right
            .current_capture()
            .expect("independent original alias diagnostics CU")
            .bodies;
        let declaration = a
            .bodies
            .iter()
            .find(|body| {
                matches!(
                    body.role,
                    ReportBodyRole::Unit(ProcedureBodyKind::OriginalDeclaration)
                ) && body.declaration_purpose == Some(ReportDeclarationPurpose::Logical)
                    && a.bodies.iter().any(|other| {
                        matches!(
                            other.role,
                            ReportBodyRole::Unit(ProcedureBodyKind::NamespaceScript)
                        ) && other.declaration_purpose.is_none()
                            && body.site.is_some()
                            && body.site == other.site
                    })
            })
            .expect(
                "actual LogicalSource declaration and NamespaceScript owners at one original site",
            );
        assert_eq!(a.bodies.len(), 2);
        assert_eq!(b.bodies.len(), 2);
        assert_eq!(declaration.declaration, Span::new(42, 54));
        let other = a
            .bodies
            .iter()
            .find(|body| {
                body.site == declaration.site
                    && matches!(
                        body.role,
                        ReportBodyRole::Unit(ProcedureBodyKind::NamespaceScript)
                    )
            })
            .unwrap();
        assert_eq!(other.declaration, Span::new(24, 55));
        assert_ne!(declaration.declaration, other.declaration);
        let joined = a
            .bodies
            .iter()
            .filter(|body| body.site == declaration.site)
            .collect::<Vec<_>>();
        assert_eq!(
            joined.len(),
            2,
            "both original actual roles remain present, never deduplicated"
        );
        assert_ne!(joined[0].id, joined[1].id);
        let correspondence = ReportBodyCorrespondence::capture(a, b)
            .expect("complete unique actual owner correspondence");
        for row in joined {
            assert_eq!(
                correspondence
                    .pairs
                    .iter()
                    .filter(|(left, _)| *left == row.id)
                    .count(),
                1
            );
        }
        assert_eq!(
            left.compare(&right),
            tcl_compiler::analyser::authenticated_report::AnalysisReportComparison::Equal
        );
        assert_alias_body_field_changes_are_unavailable(
            &left,
            right,
            ReportDeclarationPurpose::Logical,
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn actual_body_census_retains_the_complete_source_entry_domain() {
        crate::install_surfaces();
        let left = actual();
        let mut right = actual();
        let capture = right.capture.as_mut().unwrap();
        capture.bodies.entry.unknown_entry = !capture.bodies.entry.unknown_entry;
        assert!(!capture.bodies.same_request(&capture.origin));
        assert!(
            ReportBodyCorrespondence::capture(
                &left.current_capture().unwrap().bodies,
                &capture.bodies,
            )
            .is_none()
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn omitted_or_duplicate_actual_body_role_is_unavailable() {
        crate::install_surfaces();
        let left = actual();
        let mut right = actual();
        right.capture.as_mut().unwrap().bodies.bodies.pop().unwrap();
        assert!(
            ReportBodyCorrespondence::capture(
                &left.current_capture().unwrap().bodies,
                &right.capture.as_ref().unwrap().bodies,
            )
            .is_none()
        );
        let mut right = actual();
        let bodies = &mut right.capture.as_mut().unwrap().bodies.bodies;
        assert!(
            bodies.len() >= 2,
            "the genuine namespace and procedure roles are retained"
        );
        bodies[1].role = bodies[0].role;
        bodies[1].declaration = bodies[0].declaration;
        bodies[1].body_offset = bodies[0].body_offset;
        bodies[1].site = bodies[0].site.clone();
        bodies[1].source = bodies[0].source.clone();
        bodies[1].namespace = bodies[0].namespace.clone();
        bodies[1].original_word = bodies[0].original_word.clone();
        assert!(
            ReportBodyCorrespondence::capture(
                &left.current_capture().unwrap().bodies,
                &right.capture.as_ref().unwrap().bodies,
            )
            .is_none()
        );
    }
}
