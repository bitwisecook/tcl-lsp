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

use super::*;

fn value(item: &CompletionItem, config: tcl_lexer::LexerConfig) -> Vec<u8> {
    let image = tcl_lexer::SourceImage::document(&item.insert_text);
    let plan = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(item.insert_text.len()).unwrap()),
        config,
    )
    .unwrap();
    assert!(plan.fatal_tail.is_none());
    let [command] = plan.commands.as_slice() else {
        panic!("one command")
    };
    let [word] = command.words.as_slice() else {
        panic!("one source word")
    };
    assert_eq!(
        word.span(),
        tcl_lexer::Span::new(0, u32::try_from(item.insert_text.len()).unwrap())
    );
    tcl_syntax::word_rules::original_static_word_unicode_value(word).unwrap()
}

#[test]
fn source_catalogue_insertions_encode_provider_data_before_packaging_labels() {
    use tcl_registry::scoped::{ScopedCommand, ScopedCommandEnv};
    static OPS: &[tcl_registry::SubCommand] = &[tcl_registry::SubCommand {
        name: r"op\x41",
        ..tcl_registry::SubCommand::DEFAULT
    }];
    static COMMANDS: &[ScopedCommand] = &[ScopedCommand {
        name: "café $[literal]",
        arity: tcl_registry::arity::Arity::any(),
        subcommands: OPS,
        allow_unknown_subcommands: false,
        detail: "",
        hover: None,
    }];
    static ENV: ScopedCommandEnv = ScopedCommandEnv {
        name: "source catalogue",
        commands: COMMANDS,
        include_sibling_definitions: false,
        allow_unknown_commands: false,
    };
    static NESTED: tcl_registry::SubSubCommand = tcl_registry::SubSubCommand {
        name: r"nested\u0041",
        ..tcl_registry::SubSubCommand::DEFAULT
    };
    static VALUE: tcl_registry::ArgValue = tcl_registry::ArgValue {
        value: r"value\uD800",
        ..tcl_registry::ArgValue::DEFAULT
    };
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
    for (items, expected) in [
        (
            scoped_command_completions(&ENV, "", config),
            COMMANDS[0].name,
        ),
        (scoped_op_completions(&COMMANDS[0], "", config), OPS[0].name),
        (
            arg_value_completions_from_subcommands(vec![&OPS[0]], "", config),
            OPS[0].name,
        ),
        (
            sub_subcommand_completions(vec![&NESTED], "", config),
            NESTED.name,
        ),
        (
            arg_value_completions_from(vec![&VALUE], "", config),
            VALUE.value,
        ),
    ] {
        let [item] = items.as_slice() else {
            panic!("one provider candidate")
        };
        assert_eq!(item.label, expected);
        assert_eq!(value(item, config), expected.as_bytes());
        assert_ne!(item.insert_text, expected);
    }
}
