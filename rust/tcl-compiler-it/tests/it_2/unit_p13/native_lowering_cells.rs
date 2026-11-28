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

//! Moved from `tcl-compiler/src/native_lowering/cells.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::native_lowering::cells::*;
use tcl_compiler::native_lowering::ir::NativeValueId;
use tcl_source::words::SourceSite;

fn config() -> tcl_lexer::LexerConfig {
    tcl_lexer::LexerConfig::for_profile(
        tcl_registry::model::ingress::static_context_for("tcl9.0")
            .commands()
            .profile(),
    )
}

/// The exact name input of one whole variable reference under `config`,
/// read through the lexer's public `whole_var_ref` (native lowering's
/// private `whole_reference` is this projection).
fn whole_reference(word: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    let reference = tcl_lexer::word_parts::whole_var_ref(word.as_bytes(), config).ok()??;
    if reference.index.is_some() {
        word.get(1..).map(str::to_owned)
    } else {
        String::from_utf8(reference.name.to_vec()).ok()
    }
}

#[test]
fn bare_and_braced_literal_reads_share_one_native_shadow() {
    crate::install_surfaces();
    let bare = variable_word_place(
        "$a(k)",
        &SourceSite::source(tcl_lexer::Span::new(0, 5)),
        config(),
    )
    .unwrap();
    let braced = variable_word_place(
        "${a(k)}",
        &SourceSite::source(tcl_lexer::Span::new(0, 6)),
        config(),
    )
    .unwrap();
    let mut state = ShadowState::default();
    state.write(bare.clone(), NativeValueId(1));
    assert_eq!(state.read(&braced), Some(NativeValueId(1)));
    state.write(braced, NativeValueId(2));
    assert_eq!(state.read(&bare), Some(NativeValueId(2)));
}

#[test]
fn variable_reference_close_uses_the_actual_release() {
    crate::install_surfaces();
    let old = tcl_lexer::LexerConfig::for_profile(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .commands()
            .profile(),
    );
    assert_eq!(whole_reference("${a{b}c}", old), None);
    assert_eq!(
        whole_reference("${a{b}c}", config()).as_deref(),
        Some("a{b}c")
    );
}

#[test]
fn variable_words_share_literal_element_identity_and_retain_index_evaluation() {
    crate::install_surfaces();
    let site = |end| SourceSite::source(tcl_lexer::Span::new(0, end));
    let element = CellPlace::Element {
        name: "a".into(),
        key: "b".into(),
    };
    assert_eq!(
        variable_word_place("$a(b)", &site(5), config()),
        Ok(element.clone())
    );
    assert_eq!(
        variable_word_place("${a(b)}", &site(6), config()),
        Ok(element)
    );
    assert_eq!(
        variable_word_place("$x", &site(2), config()),
        Ok(CellPlace::Named { name: "x".into() })
    );
    assert_eq!(
        variable_word_place("${}", &site(3), config()),
        Ok(CellPlace::Named {
            name: String::new()
        })
    );
    assert_eq!(
        variable_word_place("$a($i)", &site(6), config()),
        Err(VariableWordDecline::Dynamic)
    );
    assert_eq!(
        variable_word_place("${a($i)}", &site(7), config()),
        Ok(CellPlace::Element {
            name: "a".into(),
            key: "$i".into()
        })
    );
    assert_eq!(
        variable_word_place("a$b", &site(3), config()),
        Err(VariableWordDecline::Dynamic)
    );
    // Compatibility text cannot borrow the extent of its bare original.
    assert_eq!(
        variable_word_place("${a(b)}", &site(5), config()),
        Err(VariableWordDecline::Ambiguous)
    );
    assert_eq!(
        variable_word_place("$x", &site(3), config()),
        Err(VariableWordDecline::Ambiguous)
    );
    assert_eq!(
        variable_word_place(
            "$a(b)",
            &SourceSite::opaque(tcl_lexer::Span::new(0, 5)),
            config()
        ),
        Err(VariableWordDecline::Ambiguous)
    );
}

#[test]
fn whole_reference_uses_native_braced_and_bare_grammar() {
    crate::install_surfaces();
    for (word, expected) in [
        ("${a-b}", Some("a-b")),
        ("${a.b}", Some("a.b")),
        ("${a(b)}", Some("a(b)")),
        ("${x}", Some("x")),
        ("${}", Some("")),
        ("$x", Some("x")),
        ("$::ns::x", Some("::ns::x")),
        ("$x_1", Some("x_1")),
        ("$a(b)", Some("a(b)")),
        ("$item-suffix", None),
        ("$a(b)(c)", None),
        ("$", None),
        ("x", None),
        ("", None),
        ("[f]", None),
        ("a$b", None),
    ] {
        assert_eq!(
            whole_reference(word, config()).as_deref(),
            expected,
            "{word}"
        );
    }
}
