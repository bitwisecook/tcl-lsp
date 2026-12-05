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

//! Ordinary UPVAR retains a level object, followed by ordered caller-name operands.

use crate::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
    NativeCompilationSelection, NativeCompilationWordShape,
};
use crate::native_compiler_word_projection::{
    NativeCompilerWordOperand, project_native_compiler_words,
};
use crate::native_compiler_words::NativeCompilerWords;
use tcl_dialect::TclVersion;

/// One original otherVar and a compiler-declared scalar destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeUpvarBinding {
    /// Original operand, evaluated immediately before this UPVAR.
    pub other: NativeCompilerWordOperand,
    /// Counted native local declaration, never a namespace/frame selector.
    pub local: Vec<u8>,
}

/// Ordinary frame-level UPVAR, distinct from namespace NSUPVAR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeUpvarInstruction {
    /// Explicit original level operand. Absence pushes registered literal `1`.
    pub level: Option<NativeCompilerWordOperand>,
    /// Native ordered local declarations and alias operations.
    pub bindings: Vec<NativeUpvarBinding>,
}

/// Missing original geometry or actual compiler-stack evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeUpvarUnavailable {
    /// Original operands do not have the native pair layout.
    Geometry,
    /// The compiler's frame conversion depends on unavailable stack context.
    Frame,
    /// The known leading object cannot be supplied to the checked frame grammar.
    LevelBytes,
    /// Original source or constant expansion ownership is unavailable.
    Source,
}

/// Project an independently admitted ordinary C UPVAR compiler.
/// This supplies neither runtime frame selection nor variable ownership.
///
/// # Errors
/// Rejects unavailable original geometry or compiler invocation context.
pub fn compile_native_upvar(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    version: TclVersion,
    context: NativeCompilationContext,
) -> Result<NativeUpvarInstruction, NativeUpvarUnavailable> {
    use NativeUpvarUnavailable as Unavailable;
    if operand_from == 0
        || version < TclVersion::V8_5
        || context.mode != NativeCompilationMode::BytecodeObject
        || context.frame != NativeCompilationFrame::ProcedureCode
    {
        return Err(Unavailable::Frame);
    }
    let projected =
        project_native_compiler_words(words, version).map_err(|_| Unavailable::Source)?;
    let operands = projected.get(operand_from..).ok_or(Unavailable::Geometry)?;
    if operands.len() < 2
        || operands
            .iter()
            .any(|word| word.shape == NativeCompilationWordShape::Expanded)
    {
        return Err(Unavailable::Geometry);
    }
    let first = operands[0]
        .literal
        .as_deref()
        .ok_or(Unavailable::Geometry)?;
    let first = std::str::from_utf8(first).map_err(|_| Unavailable::LevelBytes)?;
    let width =
        original_upvar_level_width(first, operands.len(), version).map_err(|selection| {
            if selection == NativeCompilationSelection::Unknown {
                Unavailable::Frame
            } else {
                Unavailable::Geometry
            }
        })?;
    let mut bindings = Vec::new();
    for pair in operands[width..].as_chunks::<2>().0 {
        if !matches!(
            pair[1].shape,
            NativeCompilationWordShape::Literal
                | NativeCompilationWordShape::QuotedLiteral
                | NativeCompilationWordShape::BracedLiteral
        ) {
            return Err(Unavailable::Geometry);
        }
        let local = pair[1].literal.as_deref().ok_or(Unavailable::Geometry)?;
        let selected = tcl_syntax::naming::NativeCompiledVariableRecipe::C(version)
            .scalar_name(local)
            .ok_or(Unavailable::Geometry)?;
        if !selected.scalar || selected.declaration.is_none() {
            return Err(Unavailable::Geometry);
        }
        bindings.push(NativeUpvarBinding {
            other: pair[0].operand.clone(),
            local: local.to_vec(),
        });
    }
    if bindings.is_empty() || (operands.len() - width) % 2 != 0 {
        return Err(Unavailable::Geometry);
    }
    Ok(NativeUpvarInstruction {
        level: (width == 1).then(|| operands[0].operand.clone()),
        bindings,
    })
}

/// How many leading level words C's `TclCompileUpvarCmd` compiles for an
/// `upvar` of `count` arguments whose first is the literal `first`, or why it
/// leaves the command to be invoked.
///
/// C decides on a fresh object holding `first`: under 8.5–9.0 the word is a
/// level when `TclObjGetFrame` changed that object's type, under 9.1 when it
/// returned nonzero with no frame to resolve. Neither consults the current
/// level, so the answer is the word's spelling under the release
/// ([`upvar_compiles_level_word`]). A level word with an even number of
/// words after it, or no level word with an odd number, is not compiled.
///
/// # Errors
/// [`NativeCompilationSelection::Generic`] where C invokes the command.
pub fn original_upvar_level_width(
    first: &str,
    count: usize,
    version: TclVersion,
) -> Result<usize, NativeCompilationSelection> {
    let level = upvar_compiles_level_word(first, version);
    let words = count + 1;
    match (level, words.is_multiple_of(2)) {
        (true, true) => Ok(1),
        (false, false) => Ok(0),
        _ => Err(NativeCompilationSelection::Generic),
    }
}

/// Whether `TclCompileUpvarCmd` takes the literal `word` as a level.
///
/// tclsh 8.5.19, 8.6.18, 9.0.4 and 9.1.0 disassembly of `upvar WORD x y` and
/// `upvar WORD x y z` in a fresh procedure for each word:
/// - 8.5: a word starting with a digit that `Tcl_GetInt` reads, or `#` and a
///   non-negative integer.
/// - 8.6: any number `Tcl_GetIntFromObj` parses (it leaves a double or a
///   bignum rep), or `#` and a non-negative integer.
/// - 9.0: any integer, or `#` and an integer that is zero or unsigned
///   positive.
/// - 9.1: any integer, or any word starting with `#`.
fn upvar_compiles_level_word(word: &str, version: TclVersion) -> bool {
    use tcl_syntax::number::{Number, ParseFlags, parse_whole_with};
    let numbers = ParseFlags::for_syntax(version.number_syntax());
    let integers = ParseFlags {
        integer_only: true,
        ..numbers
    };
    let c_int = |text: &str| match parse_whole_with(text, integers) {
        Some(Number::Int(value))
            if (-i64::from(u32::MAX)..=i64::from(u32::MAX)).contains(&value) =>
        {
            Some(tcl_syntax::number::native_int32_low_bits(value))
        }
        _ => None,
    };
    let any_integer = || {
        matches!(
            parse_whole_with(word, integers),
            Some(Number::Int(_) | Number::Big { .. })
        )
    };
    let hash = word.strip_prefix('#');
    match version {
        TclVersion::V8_4 => false,
        TclVersion::V8_5 => match hash {
            Some(rest) => c_int(rest).is_some_and(|level| level >= 0),
            None => {
                word.as_bytes().first().is_some_and(u8::is_ascii_digit) && c_int(word).is_some()
            }
        },
        TclVersion::V8_6 => match hash {
            Some(rest) => c_int(rest).is_some_and(|level| level >= 0),
            None => parse_whole_with(word, numbers).is_some(),
        },
        TclVersion::V9_0 => match hash {
            Some(rest) => {
                c_int(rest).is_some_and(|level| level == 0 || (level > 0 && !rest.starts_with('-')))
            }
            None => any_integer(),
        },
        TclVersion::V9_1 => hash.is_some() || any_integer(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
    use tcl_syntax::native_string::NativeStringProtocol;

    fn context() -> NativeCompilationContext {
        NativeCompilationContext {
            mode: NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ProcedureCode,
            loop_depth: 0,
            catch_depth: Some(0),
        }
    }
    fn capture_plan(source: &[u8], version: TclVersion) -> tcl_lexer::NativeScriptWordsPlan {
        let dialect = crate::InvocationDialect::for_version(version);
        native_script_words_in(
            SourceImage::native(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            LexerConfig::from_grammar(dialect.lexer_grammar),
        )
        .unwrap()
    }
    fn capture(source: &[u8], version: TclVersion) -> Vec<tcl_lexer::NativeWord> {
        capture_plan(source, version)
            .commands
            .into_iter()
            .next()
            .unwrap()
            .words
    }
    #[test]
    fn original_upvar_keeps_ordered_targets_and_opaque_local_names() {
        for version in [
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            let originals = capture(b"upvar 0 [first] alias [second] \xff", version);
            let words =
                NativeCompilerWords::capture(&originals, NativeStringProtocol::C(version)).unwrap();
            let recipe = compile_native_upvar(&words, 1, version, context()).unwrap();
            assert_eq!(recipe.level, Some(NativeCompilerWordOperand::Original(1)));
            assert_eq!(recipe.bindings.len(), 2);
            assert_eq!(
                recipe.bindings[0].other,
                NativeCompilerWordOperand::Original(2)
            );
            assert_eq!(
                recipe.bindings[1].other,
                NativeCompilerWordOperand::Original(4)
            );
            assert_eq!(recipe.bindings[0].local, b"alias");
            assert_eq!(recipe.bindings[1].local, b"\xff");
        }
    }
    #[test]
    fn upvar_original_recipe_requires_procedure_scope_and_native_simple_locals() {
        for version in [
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ] {
            for source in [
                b"upvar 0 x alias(k)".as_slice(),
                b"upvar 0 x ::alias",
                b"upvar $level x alias",
                b"upvar 0 x a\\154ias",
                b"upvar {*}$unknown",
            ] {
                let originals = capture(source, version);
                let words =
                    NativeCompilerWords::capture(&originals, NativeStringProtocol::C(version))
                        .unwrap();
                assert!(
                    compile_native_upvar(&words, 1, version, context()).is_err(),
                    "{version:?}/{source:?}"
                );
            }
            let originals = capture(b"upvar 0 x alias", version);
            let words =
                NativeCompilerWords::capture(&originals, NativeStringProtocol::C(version)).unwrap();
            for frame in [
                NativeCompilationFrame::ScriptCode,
                NativeCompilationFrame::Unknown,
            ] {
                assert_eq!(
                    compile_native_upvar(
                        &words,
                        1,
                        version,
                        NativeCompilationContext { frame, ..context() }
                    ),
                    Err(NativeUpvarUnavailable::Frame)
                );
            }
            assert_eq!(
                compile_native_upvar(
                    &words,
                    1,
                    version,
                    NativeCompilationContext {
                        mode: NativeCompilationMode::Direct,
                        ..context()
                    }
                ),
                Err(NativeUpvarUnavailable::Frame)
            );
        }
    }
}
