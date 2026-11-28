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

//! Moved from `tcl-compiler/src/analyser/class_hierarchy/source_native_counted_member_name_controls.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::analyser::class_hierarchy::*;
use tcl_compiler::analyser::mro::build_mro_map;
use tcl_compiler::analyser::mro::tcloo_linearise;
use tcl_compiler::analyser::types::ClassDef;
use tcl_compiler::analyser::types::MethodDef;

use tcl_compiler::analyser::Analyser;

#[test]
fn native_method_input_reaches_target_without_unicode_redecoding() {
    crate::install_surfaces();
    let source = "oo::class create Base {self method {m😀} {} {return ok}}; oo::class create C {superclass Base; self method {m😀} {} {next}}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.resolved_input.as_ref().unwrap().lexer_config();
    let cursor = u32::try_from(source.find("next").unwrap()).unwrap();
    let (class, member, _) = original_source_member_at(&analysis, &image, config, cursor).unwrap();
    assert!(matches!(member, SourceMemberKind::NativeMethod { .. }));
    let hierarchy = analysis.class_hierarchy();
    let provider = hierarchy
        .member_next_provider(&class, &member, &class, None, source)
        .unwrap();
    let target = class_member_def(&analysis.all_classes[provider], &member).unwrap();
    assert_eq!(
        target.name_span,
        analysis.all_classes["::Base"].class_methods["m😀"].name_span
    );
}
