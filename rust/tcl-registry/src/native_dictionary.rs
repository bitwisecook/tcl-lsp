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

//! Native dictionary argument preparation, separate from variable publication.

pub use tcl_native_model::native_dictionary::*;

use crate::InvocationWords;
use crate::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationSelection,
    NativeCompilationWordShape,
};
use tcl_dialect::TclVersion;

/// Dictionary compiler selection over a call's words, which reads the core's
/// `InvocationWords`.
pub trait NativeDictionarySelection: Sized {
    /// Select using original post-head words, their retained source shapes, and
    /// the actual C compiler environment. Missing source/value evidence abstains.
    #[must_use]
    fn select(
        self,
        ensemble: bool,
        words: InvocationWords<'_>,
        shapes: &[NativeCompilationWordShape],
        version: TclVersion,
        context: NativeCompilationContext,
    ) -> NativeCompilationSelection;
}

impl NativeDictionarySelection for NativeDictionaryCommand {
    /// Select using original post-head words, their retained source shapes, and
    /// the actual C compiler environment. Missing source/value evidence abstains.
    fn select(
        self,
        ensemble: bool,
        words: InvocationWords<'_>,
        shapes: &[NativeCompilationWordShape],
        version: TclVersion,
        context: NativeCompilationContext,
    ) -> NativeCompilationSelection {
        use NativeCompilationSelection as Selection;
        if version < self.hook_from() {
            return Selection::Generic;
        }
        let from = usize::from(ensemble);
        if shapes.len() != words.arguments().len()
            || shapes.len() < from
            || shapes.contains(&NativeCompilationWordShape::Opaque)
        {
            return Selection::Unknown;
        }
        if shapes.contains(&NativeCompilationWordShape::Expanded) {
            // TclParseCommand can flatten a literal expanded list before a
            // dictionary compiler sees it. Unprojected source expansion does
            // not prove that the original compiler declined.
            return Selection::Unknown;
        }
        if ensemble && !simple(shapes[0]) {
            return Selection::Generic;
        }
        let operands = &shapes[from..];
        let args = words.arguments().slice_from(from);
        let count = operands.len();
        if !self.valid_operand_count(count) {
            return Selection::Generic;
        }
        if matches!(self, Self::Info | Self::Keys | Self::Size | Self::Values) {
            return self.named(from);
        }
        // The pinned C9.1 replace compiler checks `% 1`, not pair parity.
        // An unmatched pair has no safe authored opcode recipe here.
        if self == Self::Replace && count.is_multiple_of(2) {
            return Selection::Unknown;
        }
        if matches!(
            self,
            Self::Append | Self::Lappend | Self::Set | Self::Unset | Self::Incr | Self::Update
        ) {
            if context.frame == NativeCompilationFrame::Unknown {
                return Selection::Unknown;
            }
            if simple(operands[0]) && args.literal_at(0).is_none() {
                return Selection::Unknown;
            }
            let local = context.frame == NativeCompilationFrame::ProcedureCode
                && simple(operands[0])
                && args.literal_at(0).is_some_and(local_scalar);
            if !local {
                return self.local_fallback(from, version);
            }
        }
        if self == Self::Incr
            && count == 3
            && let Some(selection) = select_increment_amount(self, from, args, operands[2], version)
        {
            return selection;
        }
        if matches!(self, Self::For | Self::Map) {
            return self.select_iteration(from, args.literal_at(0), operands, version, context);
        }
        if self == Self::Update
            && (!simple(*operands.last().expect("validated update arity"))
                || (2..count - 1).step_by(2).any(|index| {
                    !simple(operands[index]) || !args.literal_at(index).is_some_and(local_scalar)
                }))
        {
            return self.local_fallback(from, version);
        }
        // TclCompileDictCreateCmd: a non-constant C8.6/C9.0 form needs an
        // anonymous local, so outside a procedure it is the basic invocation.
        if self == Self::Create
            && version < TclVersion::V9_1
            && !(0..count).all(|index| simple(operands[index]) && args.literal_at(index).is_some())
        {
            match context.frame {
                NativeCompilationFrame::Unknown => return Selection::Unknown,
                NativeCompilationFrame::ScriptCode => return self.named(from),
                NativeCompilationFrame::ProcedureCode => {}
            }
        }
        if self == Self::Merge && count >= 2 {
            match context.frame {
                NativeCompilationFrame::Unknown => return Selection::Unknown,
                NativeCompilationFrame::ScriptCode => return self.named(from),
                NativeCompilationFrame::ProcedureCode => {}
            }
        }
        if self == Self::With {
            if !simple(operands[count - 1]) {
                return self.named(from);
            }
            if context.frame != NativeCompilationFrame::ProcedureCode {
                // TclIsEmptyToken also accepts comments and whitespace. A
                // nonempty value needs that lexer-owned test, not trim().
                match args.literal_at(count - 1) {
                    Some("") => {}
                    _ => return Selection::Unknown,
                }
            }
        }
        self.inline()
    }
}

fn select_increment_amount(
    command: NativeDictionaryCommand,
    from: usize,
    args: crate::InvocationArguments<'_>,
    shape: NativeCompilationWordShape,
    version: TclVersion,
) -> Option<NativeCompilationSelection> {
    if shape == NativeCompilationWordShape::BackslashLiteral {
        return Some(NativeCompilationSelection::Unknown);
    }
    let Some(amount) = args.literal_at(2) else {
        return Some(command.local_fallback(from, version));
    };
    // Tcl_GetIntFromObj uses native numeric syntax; do not borrow Rust
    // integer parsing for a compiler constant whose conversion is unproved.
    if !simple(shape)
        || !amount.bytes().all(|byte| byte.is_ascii_digit())
        || (amount.len() > 1 && amount.starts_with('0'))
    {
        return Some(NativeCompilationSelection::Unknown);
    }
    if amount.parse::<i32>().is_err() {
        return Some(command.local_fallback(from, version));
    }
    None
}

#[cfg(test)]
mod compiler_tests {
    use super::*;
    use crate::native_compilation::{NativeNamedInvocationProtocol, NativeWordSelection};
    use crate::native_compiler_words::NativeCompilerWords;
    use crate::{IntrinsicId, SemanticOperationId};

    #[test]
    fn dictionary_variable_ordinal_matches_current_native_key_values() {
        // Native proof: naming.dictionary-variable.original-counted-values
        // docs/design/analysis/name-resolution-proofs/dictionary-variable-original-counted-values.md
        let jim = tcl_native_model::InvocationDialect::of_profile(
            crate::model::resolve_environment("jim").unit_profile(),
        );
        let cases: &[(&str, &[u8], &[u8])] = &[
            ("simple", b"k FIRST", b"k"),
            ("duplicate-last", b"k FIRST k LAST", b"k"),
            ("raw-zero", b"k\0t RAW", b"k\0t"),
            ("modified-zero", b"k\xc0\x80t MOD", b"k\xc0\x80t"),
            ("surrogate", b"k\xed\xa0\x80 SUR", b"k\xed\xa0\x80"),
            ("colon", b"::k COLON", b"::k"),
            ("odd", b"k", b"k"),
            ("missing", b"k VALUE", b"other"),
            ("mutated", b"k LAST", b"k"),
        ];
        let fixture =
            include_str!("../tests/data/native_dictionary_variable_values/observations.tsv");
        for row in fixture.lines().filter(|row| !row.starts_with('#')) {
            let fields: Vec<_> = tcl_test_support::fixture::tsv_fields(row).collect();
            let (_, root, key) = cases
                .iter()
                .find(|(label, _, _)| *label == fields[1])
                .unwrap();
            if fields[0] == "jim" {
                let ordinal = jim.dictionary_variable_value_ordinal(root, key);
                if fields[2] == "0" {
                    use std::fmt::Write;
                    let elements = tcl_syntax::list::split_native_list_bytes(
                        root,
                        tcl_syntax::native_string::NativeStringProtocol::Jim084,
                    )
                    .unwrap();
                    let mut hex = String::new();
                    for byte in elements[ordinal.expect("native successful member")].iter() {
                        write!(hex, "{byte:02x}").expect("writing to a string succeeds");
                    }
                    assert_eq!(hex, fields[3], "{}", fields[1]);
                } else {
                    assert_eq!(ordinal, None, "{}", fields[1]);
                }
            } else {
                let profile = crate::model::resolve_environment(
                    tcl_dialect::TclVersion::profile_name_for(&fields[0][..3])
                        .expect("captured release"),
                );
                let dialect =
                    tcl_native_model::InvocationDialect::of_profile(profile.unit_profile());
                assert_eq!(dialect.dictionary_variable_value_ordinal(root, key), None);
                assert_eq!(
                    fields[2], "1",
                    "C scalar root is not a Jim dictionary variable"
                );
            }
        }
        assert_eq!(jim.dictionary_variable_root_valid(b"k"), Some(false));
        assert_eq!(jim.dictionary_variable_root_valid(b"k VALUE"), Some(true));
        assert_eq!(
            jim.dictionary_variable_value_ordinal(b"k FIRST k LAST", b"k"),
            Some(3)
        );
        assert_eq!(
            jim.dictionary_variable_value_ordinal(b"k\0t RAW", b"k"),
            None
        );
        assert_eq!(
            jim.dictionary_variable_value_ordinal(b"k\xc0\x80t MOD", b"k\0t"),
            None
        );
        assert_eq!(
            jim.dictionary_variable_value_ordinal(b"k\xed\xa0\x80 SUR", b"k\xed\xa0\x81"),
            None
        );
    }

    fn procedure() -> NativeCompilationContext {
        NativeCompilationContext {
            frame: NativeCompilationFrame::ProcedureCode,
            ..NativeCompilationContext::default()
        }
    }

    #[test]
    fn compiler_versions_are_independent_of_dictionary_handler_presence() {
        for command in [
            NativeDictionaryCommand::Create,
            NativeDictionaryCommand::With,
        ] {
            assert_eq!(command.hook_from(), TclVersion::V8_6);
            assert_eq!(
                command.select(
                    true,
                    InvocationWords::literals("dict", &[command.lookup().member]),
                    &[NativeCompilationWordShape::Literal],
                    TclVersion::V8_5,
                    procedure()
                ),
                NativeCompilationSelection::Generic
            );
        }
        assert_eq!(
            NativeDictionaryCommand::GetDefault.hook_from(),
            TclVersion::V9_0
        );
        assert_eq!(NativeDictionaryCommand::Keys.hook_from(), TclVersion::V9_1);
    }

    /// `TclParseCommand` splits a pure-TEXT `{*}` literal into simple words, so
    /// `TclCompileDictCreateCmd` sees exactly the words spelled out; a member it
    /// cannot split keeps `EXPAND_WORD` and the compileProc is skipped.
    #[test]
    fn a_flattened_literal_expansion_selects_as_its_spelled_out_words() {
        use crate::native_compiler_words::NativeCompilerWords;
        let context = NativeCompilationContext {
            mode: crate::native_compilation::NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ProcedureCode,
            ..Default::default()
        };
        for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            let profile =
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
            let select = |source: &str| {
                let image = tcl_lexer::SourceImage::native(source.as_bytes());
                let parsed = tcl_lexer::native_script_words_in(
                    image,
                    tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                    tcl_lexer::LexerConfig::from_grammar(profile.grammar),
                )
                .unwrap();
                let words = NativeCompilerWords::capture(
                    &parsed.commands[0].words,
                    dialect.native_string_protocol().unwrap(),
                )
                .unwrap();
                NativeDictionaryCommand::Create
                    .spec(true)
                    .select_native_words(&words, 1, Some(dialect), context)
            };
            for (expanded, spelled) in [
                ("dict create {*}{a 1 b 2}", "dict create a 1 b 2"),
                ("dict create k $v {*}{a 1}", "dict create k $v a 1"),
                ("dict create {*}{a 1 b}", "dict create a 1 b"),
            ] {
                assert_eq!(select(expanded), select(spelled), "{version:?} {expanded}");
            }
            assert_ne!(
                select("dict create a 1 b 2"),
                NativeCompilationSelection::Unknown,
                "{version:?}"
            );
            assert_eq!(
                select(r"dict create {*}{a \x41}"),
                NativeCompilationSelection::Generic,
                "{version:?}"
            );
        }
    }

    #[test]
    fn original_dictionary_85_nonlocal_fallback_is_generic() {
        let source = "dict incr d a 5";
        let version = TclVersion::V8_5;
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
        let image = tcl_lexer::SourceImage::native(source.as_bytes());
        let parsed = tcl_lexer::native_script_words_in(
            image,
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        )
        .unwrap();
        let words = crate::native_compiler_words::NativeCompilerWords::capture(
            &parsed.commands[0].words,
            dialect.native_string_protocol().unwrap(),
        )
        .unwrap();
        let context = NativeCompilationContext {
            mode: crate::native_compilation::NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ScriptCode,
            ..NativeCompilationContext::default()
        };
        assert_eq!(
            NativeDictionaryCommand::Incr
                .spec(true)
                .select_native_words(&words, 1, Some(dialect), context,),
            NativeCompilationSelection::Generic
        );
    }

    #[test]
    fn local_dictionary_fallback_retains_the_original_private_worker() {
        let command = NativeDictionaryCommand::Incr;
        let values = ["incr", "::d", "key"];
        let words = InvocationWords::literals("dict", &values);
        let shapes = [NativeCompilationWordShape::Literal; 3];
        assert_eq!(
            command.select(true, words, &shapes, TclVersion::V8_5, procedure()),
            NativeCompilationSelection::Generic
        );
        let NativeCompilationSelection::NamedInvocation {
            lookup,
            arguments_from,
            protocol,
        } = command.select(true, words, &shapes, TclVersion::V8_6, procedure())
        else {
            panic!("native named worker fallback");
        };
        assert_eq!(lookup.slot, "::tcl::dict::incr");
        assert_eq!(arguments_from, 1);
        assert_eq!(protocol, NativeNamedInvocationProtocol::Direct);
        let inline = command.select(
            false,
            InvocationWords::literals("::tcl::dict::incr", &["d", "key"]),
            &[NativeCompilationWordShape::Literal; 2],
            TclVersion::V8_6,
            procedure(),
        );
        assert!(matches!(
            inline,
            NativeCompilationSelection::Inline {
                operation: SemanticOperationId::Intrinsic(IntrinsicId::DictIncr),
                ..
            }
        ));
    }

    #[test]
    fn unprojected_expansion_and_unproved_numeric_syntax_remain_unknown() {
        assert_eq!(
            NativeDictionaryCommand::Create.select(
                true,
                InvocationWords::structured(
                    crate::InvocationWord::Literal("dict"),
                    &[
                        crate::InvocationWord::Literal("create"),
                        crate::InvocationWord::Expanded
                    ]
                ),
                &[
                    NativeCompilationWordShape::Literal,
                    NativeCompilationWordShape::Expanded
                ],
                TclVersion::V9_1,
                procedure()
            ),
            NativeCompilationSelection::Unknown
        );
        assert_eq!(
            NativeDictionaryCommand::Incr.select(
                false,
                InvocationWords::literals("::tcl::dict::incr", &["d", "key", "010"]),
                &[NativeCompilationWordShape::Literal; 3],
                TclVersion::V8_6,
                procedure()
            ),
            NativeCompilationSelection::Unknown
        );
    }

    #[test]
    fn dictionary_fallback_retains_original_declarations_in_shared_instruction_receipt() {
        use crate::native_compilation::NativeCompilationSelection;
        use crate::native_compilation::NativeWordSelection;
        use crate::native_control_compilation::NativeControlPreparationStep as Step;
        use crate::native_instruction_plan::{NativeInstructionPlan, native_instruction_plan};
        use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
        use tcl_syntax::native_string::NativeStringProtocol;
        for version in [
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            let source = b"dict update d [key] a(x) {set never VALUE}";
            let parsed = native_script_words_in(
                SourceImage::native(source.as_slice()),
                Span::new(0, u32::try_from(source.len()).unwrap()),
                LexerConfig::from_grammar(dialect.lexer_grammar),
            )
            .unwrap();
            let captured = NativeCompilerWords::capture(
                &parsed.commands[0].words,
                NativeStringProtocol::C(version),
            )
            .unwrap();
            let context = NativeCompilationContext {
                mode: crate::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ProcedureCode,
                ..NativeCompilationContext::default()
            };
            let spec = NativeDictionaryCommand::Update.spec(true);
            let selected = spec.select_native_words(&captured, 1, Some(dialect), context);
            let plan =
                native_instruction_plan(spec, selected, &captured, 1, dialect, context).unwrap();
            let preparations = if version == TclVersion::V8_5 {
                assert_eq!(selected, NativeCompilationSelection::Generic);
                let NativeInstructionPlan::GenericPreparation(preparations) = plan else {
                    panic!("original generic receipt")
                };
                preparations
            } else {
                assert!(matches!(
                    selected,
                    NativeCompilationSelection::NamedInvocation { .. }
                ));
                let NativeInstructionPlan::NamedInvocation(recipe) = plan else {
                    panic!("original named receipt")
                };
                recipe.preparations
            };
            assert_eq!(
                preparations,
                [
                    Step::DeclareLocal(b"d".to_vec()),
                    Step::DeclareLocal(b"a".to_vec())
                ]
            );
        }
    }
}
