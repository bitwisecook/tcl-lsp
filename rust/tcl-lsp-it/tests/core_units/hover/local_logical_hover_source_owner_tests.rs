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

use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_assist::hover::hover;

fn logical_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn local_logical_hover_uses_current_procedure_class_and_member_owners() {
    super::super::install_surfaces();
    let source = "proc p {arg} {return $arg}; p 1";
    let analysis = logical_analysis(source);
    assert!(analysis.allows_retained_logical_declaration_advice());
    let call_cursor = u32::try_from(source.rfind("p 1").unwrap()).unwrap();
    let call = hover(source, 0, call_cursor, &analysis, None)
        .expect("current original Logical call candidate");
    assert!(call.value.contains("Possible procedure"));
    assert!(call.value.contains("proc ::p {arg} {...}"));

    let class_source = "oo::class create C {method m {} {}}";
    let class_analysis = logical_analysis(class_source);
    let class_cursor = u32::try_from(class_source.find("C {").unwrap()).unwrap();
    let class_hover = hover(class_source, 0, class_cursor, &class_analysis, None)
        .expect("source-owned class hover");
    assert!(class_hover.value.contains("oo::class create ::C"));
    assert!(!class_hover.value.contains("provider and dispatch"));

    let member_cursor = u32::try_from(class_source.find("m {} {").unwrap()).unwrap();
    let member = hover(class_source, 0, member_cursor, &class_analysis, None)
        .expect("current original Logical member candidate");
    assert!(
        member.value.contains("**method** `::C::m`"),
        "{}",
        member.value
    );
    assert!(!member.value.contains("provider and dispatch"));
}
