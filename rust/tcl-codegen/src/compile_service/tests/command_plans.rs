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

//! Byte command plans: fatal tails, opaque prefixes, entry lookup and the release grammar a runtime script is planned under.

use super::*;

#[test]
fn fatal_tail_geometry_uses_kind_independently_of_message() {
    let config =
        LexerConfig::from_grammar(tcl_dialect::DialectProfile::find("tcl8.4").unwrap().grammar);
    for source in [
        b"set before OK\nset x \"abc".as_slice(),
        b"set before OK\nset x {abc",
        b"set before OK\nset x [bad",
        b"set before OK\nset x \"\xffabc",
    ] {
        let image = tcl_lexer::SourceImage::native(source);
        let region = tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap());
        let fatal = tcl_lexer::native_script_words_in(image, region, config)
            .unwrap()
            .fatal_tail
            .unwrap();
        let start = fatal.command_start as usize;
        let expected = fatal_tail_frame_bytes(source, start, fatal.cut);
        assert_ne!(expected.command_text.len(), 0, "{source:?}");
        for message in [
            "",
            "different wording with 'quotes'",
            tcl_lexer::MISSING_QUOTE,
            tcl_lexer::MISSING_CLOSE_BRACE,
            tcl_lexer::MISSING_CLOSE_BRACKET,
        ] {
            let mut changed = fatal.cut;
            changed.message = message;
            let observed = fatal_tail_frame_bytes(source, start, changed);
            assert_eq!(observed.message, message);
            assert_eq!(observed.command_text, expected.command_text);
            assert_eq!(
                observed.compilation_command_text,
                expected.compilation_command_text
            );
            assert_eq!(observed.line, expected.line);
        }
        for kind in [
            tcl_lexer::ParseIssueKind::MissingQuote,
            tcl_lexer::ParseIssueKind::MissingBrace,
            tcl_lexer::ParseIssueKind::MissingBracket,
        ] {
            if kind == fatal.cut.kind {
                continue;
            }
            let mut changed = fatal.cut;
            changed.kind = kind;
            let unavailable = fatal_tail_frame_bytes(source, start, changed);
            assert_eq!(unavailable.message, expected.message);
            assert!(unavailable.compilation_command_text.is_none());
            assert_eq!(unavailable.command_text, [] as [u8; 0]);
        }
    }
}

#[test]
fn immutable_byte_entry_lookup_keeps_names_incarnations_and_residuals() {
    use tcl_core_types::{ByteNamespacePath, NameBytes, NativeByteCommandSlot};
    use tcl_runtime_api::native_compilation::{
        NativeCommandImplementation, NativeCommandLookupUnavailable, NativeCompilationBinding,
        NativeCompilationNamespace, NativeCompilerHookPresence,
    };
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let point = tcl_registry::model::ingress::default_execution_point_for_profile(profile)
        .expect("actual known native environment execution point");
    let mut entry = policy_entry(profile, point);
    let local = ByteNamespacePath::from_segments([b"N".as_slice()]);
    entry.closed = true;
    entry.current_namespace = 2;
    entry.namespaces = vec![
        NativeCompilationNamespace {
            path: ByteNamespacePath::root(),
            jim_namespace_object: None,
            token: 1,
            visible: true,
            exports: vec![],
            command_path: vec![],
            unknown_handler: None,
        },
        NativeCompilationNamespace {
            path: local.clone(),
            jim_namespace_object: None,
            token: 2,
            visible: false,
            exports: vec![],
            command_path: vec![],
            unknown_handler: None,
        },
        NativeCompilationNamespace {
            path: local.clone(),
            jim_namespace_object: None,
            token: 9,
            visible: true,
            exports: vec![],
            command_path: vec![],
            unknown_handler: None,
        },
    ];
    let binding = |namespace_token, token| NativeCompilationBinding {
        slot: NativeByteCommandSlot::new(local.clone(), NameBytes::from(b"k\xff".as_slice())),
        namespace_token,
        token,
        implementation_generation: token,
        implementation: NativeCommandImplementation::Opaque,
        compiler_hook: NativeCompilerHookPresence::Absent,
        compiler: None,
        procedure_header: None,
        has_execution_trace: false,
    };
    entry.commands = vec![binding(2, 12), binding(9, 19)].into();
    assert_eq!(
        entry
            .lookup_command_bytes(2, b"k\xff\0tail")
            .unwrap()
            .unwrap()
            .token,
        12
    );
    assert_eq!(
        entry
            .lookup_command_bytes(2, b"::N::k\xff")
            .unwrap()
            .unwrap()
            .token,
        19
    );
    assert!(entry.lookup_command_bytes(2, b"absent").unwrap().is_none());
    assert_eq!(
        entry.lookup_command_bytes(2, b"child::k\xff"),
        Err(NativeCommandLookupUnavailable::RetainedDescendant)
    );
    entry.commands.push(binding(2, 22));
    assert_eq!(
        entry.lookup_command_bytes(2, b"k\xff"),
        Err(NativeCommandLookupUnavailable::ConflictingBinding)
    );
    entry.closed = false;
    assert_eq!(
        entry.lookup_command_bytes(2, b"k\xff"),
        Err(NativeCommandLookupUnavailable::OpenTable)
    );
}
