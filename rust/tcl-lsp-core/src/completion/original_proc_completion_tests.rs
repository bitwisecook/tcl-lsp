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

fn inserted_slot(
    item: &CompletionItem,
    config: tcl_lexer::LexerConfig,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> tcl_core_types::ByteCommandSlot {
    let image = tcl_lexer::SourceImage::document(&item.insert_text);
    let command = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(item.insert_text.len()).unwrap()),
        config,
    )
    .unwrap();
    assert_eq!(command.commands.len(), 1);
    assert_eq!(command.commands[0].words.len(), 1);
    let key = tcl_names::word::SignatureSourceNameKey::from_original_native_word(
        &command.commands[0].words[0],
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
        policy,
    )
    .unwrap();
    tcl_compiler::signature_scan::scope::SignatureSourceCommand::procedure_from_key(
        &tcl_names::namespace::SignatureNamespaceScope::C(
            tcl_core_types::ByteNamespacePath::root(),
        ),
        &key,
    )
    .unwrap()
    .slot()
    .clone()
}
