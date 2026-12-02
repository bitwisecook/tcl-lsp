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

//! The framework front end's use of the original source: which words select a
//! declaration, how bodies keep their coordinates, and what the closed DSL
//! refuses. All through `compile_module`.

use bpf_tcl_ir::{BpfDiag, compile_module};

#[test]
fn original_head_selection_decodes_configured_words_and_distinguishes_dynamic_or_missing() {
    crate::install_surfaces();
    for head in [r"\x64eny", "{deny}", "\"deny\""] {
        let error = compile_module(&format!("{head} drop\nwhen XDP {{drop}}\n")).unwrap_err();
        assert_eq!(error.code, BpfDiag::CapabilityDenied, "{head}");
    }
    assert!(compile_module("not_bpf arg\nwhen XDP {pass}\n").is_err());
    let dynamic = compile_module("$head arg\nwhen XDP {pass}\n").unwrap_err();
    assert_eq!(dynamic.code, BpfDiag::OutOfSubset);
}

#[test]
fn unselected_declaration_heads_decline_without_effect() {
    crate::install_surfaces();
    for source in [
        "skip drop\nwhen XDP {drop}\n",
        "ignore xdp eth0\nwhen XDP {pass}\n",
        "ignored eth\nwhen XDP {pass}\n",
    ] {
        assert!(compile_module(source).is_err(), "{source}");
    }
}

#[test]
fn only_the_selected_when_header_body_enters_its_phase() {
    crate::install_surfaces();
    let text = "when XDP priority 7 {drop}";
    let module = compile_module(text).unwrap();
    assert_eq!(
        module.programs[0].source_base as usize,
        text.find("drop").unwrap()
    );
    assert_eq!(module.programs[0].priority, 7);
}

#[test]
fn a_continued_body_line_is_not_taken_as_literal_geometry() {
    crate::install_surfaces();
    // Inside braces Tcl folds a backslash-newline and the whitespace after it
    // into one space, so the cooked body differs from its source bytes and
    // has no literal geometry. The front end refuses such a body at its event
    // word rather than map spans through text it does not hold; the same body
    // on one line compiles.
    let error = compile_module("when XDP {pass\\\n }\n").unwrap_err();
    assert_eq!(error.code, BpfDiag::BadArity);
    assert_eq!(
        error.msg,
        "when body requires unchanged original literal source"
    );
    assert_eq!(error.span.as_range(), 5..8);
    compile_module("when XDP {pass }\n").expect("the one-line body compiles");
}

#[test]
fn mixed_template_origins_keep_actual_selections() {
    crate::install_surfaces();
    compile_module(
        r"template t {{a b}} {setint result {${a b}}}
when XDP {use t {a b=7}; pass}",
    )
    .expect("reached use decodes actual original scalar words and retains template body source");
    compile_module("profile p {field setint 0 8}\ntemplate t {v} {}\nwhen XDP {use t v=1; pass}")
        .expect("generated scalar binding cannot become a same-spelling profile field");
    compile_module("template t {} {loop 1 i {setint value 1}}\nwhen XDP {use t; pass}")
        .expect("mixed template and handler coordinates retain their actual command selections");
}

#[test]
fn closed_bpf_effect_phase_accepts_static_socket_program_and_refuses_substitution() {
    crate::install_surfaces();
    compile_module("when SOCKET_FILTER {map m hash 4 8 1; accept}")
        .expect("static selected BPF operations have no Tcl call effects");
    assert!(compile_module("when SOCKET_FILTER {map m hash 4 8 1; accept [unknown]}").is_err());
}

#[test]
fn a_verdict_foreign_to_the_program_type_is_refused_not_mistaken_for_a_missing_selection() {
    crate::install_surfaces();
    // Socket filters use accept/drop; `pass` stays a selected command and is
    // refused by program-type validation, with its own message.
    let error = compile_module("when SOCKET_FILTER {map m hash 4 8 1; pass}").unwrap_err();
    assert_eq!(error.code, BpfDiag::OutOfSubset);
    assert!(
        error.msg.contains("`pass` is not a valid verdict"),
        "{error:?}"
    );
}
