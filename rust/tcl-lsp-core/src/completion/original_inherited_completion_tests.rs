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

fn selected_bytes(
    item: &CompletionItem,
    record: &tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata<
        tcl_compiler::analyser::ClassDef,
    >,
) -> Vec<u8> {
    let key = record.name_input();
    let image = tcl_lexer::SourceImage::document(&item.insert_text);
    let plan = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(item.insert_text.len()).unwrap()),
        key.lexer_config(),
    )
    .unwrap();
    let [command] = plan.commands.as_slice() else {
        panic!("one inserted command word");
    };
    let [word] = command.words.as_slice() else {
        panic!("one inserted selector");
    };
    tcl_names::word::SignatureSourceNameKey::from_original_native_word(
        word,
        key.word_value_rules(),
        key.policy(),
    )
    .unwrap()
    .bytes()
    .to_vec()
}
