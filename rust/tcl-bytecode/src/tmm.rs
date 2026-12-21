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

//! Instruction encoding for BIG-IP TMM 21.1.0.1 build 0.0.26.
//!
//! This profile covers instruction streams. Literal tables, command maps,
//! exception ranges and auxiliary data are separate from the instruction bytes.

use std::fmt;

use crate::{FunctionAsm, Op, Operand};

/// Integer representation of an inline operand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperandKind {
    /// Signed one-byte integer.
    I8,
    /// Unsigned one-byte integer.
    U8,
    /// Signed big-endian four-byte integer.
    I32,
    /// Unsigned big-endian four-byte integer.
    U32,
}

impl OperandKind {
    const fn width(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I32 | Self::U32 => 4,
        }
    }
}

/// One descriptor in the TMM instruction table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Opcode {
    /// Numeric byte in the TMM instruction stream.
    pub byte: u8,
    /// Mnemonic used by TMM.
    pub mnemonic: &'static str,
    /// Corresponding internal operation, when the layouts agree.
    pub op: Option<Op>,
    /// Net stack change as declared by the table, or `None` for the
    /// operand-dependent sentinel.
    pub stack_effect: Option<i8>,
    /// Inline operands in encoding order.
    pub operands: &'static [OperandKind],
}

impl Opcode {
    /// Total instruction width including the opcode.
    #[must_use]
    pub fn width(self) -> usize {
        1 + self.operands.iter().map(|kind| kind.width()).sum::<usize>()
    }
}

const fn opcode(
    byte: u8,
    mnemonic: &'static str,
    op: Option<Op>,
    stack_effect: Option<i8>,
    operands: &'static [OperandKind],
) -> Opcode {
    Opcode {
        byte,
        mnemonic,
        op,
        stack_effect,
        operands,
    }
}

use OperandKind::{I8, I32, U8, U32};

// The base descriptors follow the Tcl 8.4.19 instruction table. The legacy
// math calls and foreach pair have raw descriptors because their execution
// contracts differ from the internal compiler instruction set.
#[rustfmt::skip]
static OPCODES: [Opcode; 102] = [
    opcode(0x00, "done", Some(Op::DONE), Some(-1), &[]),
    opcode(0x01, "push1", Some(Op::PUSH1), Some(1), &[U8]),
    opcode(0x02, "push4", Some(Op::PUSH4), Some(1), &[U32]),
    opcode(0x03, "pop", Some(Op::POP), Some(-1), &[]),
    opcode(0x04, "dup", Some(Op::DUP), Some(1), &[]),
    opcode(0x05, "concat1", Some(Op::STR_CONCAT1), None, &[U8]),
    opcode(0x06, "invokeStk1", Some(Op::INVOKE_STK1), None, &[U8]),
    opcode(0x07, "invokeStk4", Some(Op::INVOKE_STK4), None, &[U32]),
    opcode(0x08, "evalStk", Some(Op::EVAL_STK), Some(0), &[]),
    opcode(0x09, "exprStk", Some(Op::EXPR_STK), Some(0), &[]),
    opcode(0x0a, "loadScalar1", Some(Op::LOAD_SCALAR1), Some(1), &[U8]),
    opcode(0x0b, "loadScalar4", Some(Op::LOAD_SCALAR4), Some(1), &[U32]),
    opcode(0x0c, "loadScalarStk", Some(Op::LOAD_SCALAR_STK), Some(0), &[]),
    opcode(0x0d, "loadArray1", Some(Op::LOAD_ARRAY1), Some(0), &[U8]),
    opcode(0x0e, "loadArray4", Some(Op::LOAD_ARRAY4), Some(0), &[U32]),
    opcode(0x0f, "loadArrayStk", Some(Op::LOAD_ARRAY_STK), Some(-1), &[]),
    opcode(0x10, "loadStk", Some(Op::LOAD_STK), Some(0), &[]),
    opcode(0x11, "storeScalar1", Some(Op::STORE_SCALAR1), Some(0), &[U8]),
    opcode(0x12, "storeScalar4", Some(Op::STORE_SCALAR4), Some(0), &[U32]),
    opcode(0x13, "storeScalarStk", Some(Op::STORE_SCALAR_STK), Some(-1), &[]),
    opcode(0x14, "storeArray1", Some(Op::STORE_ARRAY1), Some(-1), &[U8]),
    opcode(0x15, "storeArray4", Some(Op::STORE_ARRAY4), Some(-1), &[U32]),
    opcode(0x16, "storeArrayStk", Some(Op::STORE_ARRAY_STK), Some(-2), &[]),
    opcode(0x17, "storeStk", Some(Op::STORE_STK), Some(-1), &[]),
    opcode(0x18, "incrScalar1", Some(Op::INCR_SCALAR1), Some(0), &[U8]),
    opcode(0x19, "incrScalarStk", Some(Op::INCR_SCALAR_STK), Some(-1), &[]),
    opcode(0x1a, "incrArray1", Some(Op::INCR_ARRAY1), Some(-1), &[U8]),
    opcode(0x1b, "incrArrayStk", Some(Op::INCR_ARRAY_STK), Some(-2), &[]),
    opcode(0x1c, "incrStk", Some(Op::INCR_STK), Some(-1), &[]),
    opcode(0x1d, "incrScalar1Imm", Some(Op::INCR_SCALAR1_IMM), Some(1), &[U8, I8]),
    opcode(0x1e, "incrScalarStkImm", Some(Op::INCR_SCALAR_STK_IMM), Some(0), &[I8]),
    opcode(0x1f, "incrArray1Imm", Some(Op::INCR_ARRAY1_IMM), Some(0), &[U8, I8]),
    opcode(0x20, "incrArrayStkImm", Some(Op::INCR_ARRAY_STK_IMM), Some(-1), &[I8]),
    opcode(0x21, "incrStkImm", Some(Op::INCR_STK_IMM), Some(0), &[I8]),
    opcode(0x22, "jump1", Some(Op::JUMP1), Some(0), &[I8]),
    opcode(0x23, "jump4", Some(Op::JUMP4), Some(0), &[I32]),
    opcode(0x24, "jumpTrue1", Some(Op::JUMP_TRUE1), Some(-1), &[I8]),
    opcode(0x25, "jumpTrue4", Some(Op::JUMP_TRUE4), Some(-1), &[I32]),
    opcode(0x26, "jumpFalse1", Some(Op::JUMP_FALSE1), Some(-1), &[I8]),
    opcode(0x27, "jumpFalse4", Some(Op::JUMP_FALSE4), Some(-1), &[I32]),
    opcode(0x28, "lor", Some(Op::LOR), Some(-1), &[]),
    opcode(0x29, "land", Some(Op::LAND), Some(-1), &[]),
    opcode(0x2a, "bitor", Some(Op::BITOR), Some(-1), &[]),
    opcode(0x2b, "bitxor", Some(Op::BITXOR), Some(-1), &[]),
    opcode(0x2c, "bitand", Some(Op::BITAND), Some(-1), &[]),
    opcode(0x2d, "eq", Some(Op::EQ), Some(-1), &[]),
    opcode(0x2e, "neq", Some(Op::NEQ), Some(-1), &[]),
    opcode(0x2f, "lt", Some(Op::LT), Some(-1), &[]),
    opcode(0x30, "gt", Some(Op::GT), Some(-1), &[]),
    opcode(0x31, "le", Some(Op::LE), Some(-1), &[]),
    opcode(0x32, "ge", Some(Op::GE), Some(-1), &[]),
    opcode(0x33, "lshift", Some(Op::LSHIFT), Some(-1), &[]),
    opcode(0x34, "rshift", Some(Op::RSHIFT), Some(-1), &[]),
    opcode(0x35, "add", Some(Op::ADD), Some(-1), &[]),
    opcode(0x36, "sub", Some(Op::SUB), Some(-1), &[]),
    opcode(0x37, "mult", Some(Op::MULT), Some(-1), &[]),
    opcode(0x38, "div", Some(Op::DIV), Some(-1), &[]),
    opcode(0x39, "mod", Some(Op::MOD), Some(-1), &[]),
    opcode(0x3a, "uplus", Some(Op::UPLUS), Some(0), &[]),
    opcode(0x3b, "uminus", Some(Op::UMINUS), Some(0), &[]),
    opcode(0x3c, "bitnot", Some(Op::BITNOT), Some(0), &[]),
    opcode(0x3d, "not", Some(Op::NOT), Some(0), &[]),
    opcode(0x3e, "callBuiltinFunc1", None, Some(1), &[U8]),
    opcode(0x3f, "callFunc1", None, None, &[U8]),
    opcode(0x40, "tryCvtToNumeric", Some(Op::TRY_CVT_TO_NUMERIC), Some(0), &[]),
    opcode(0x41, "break", Some(Op::BREAK), Some(0), &[]),
    opcode(0x42, "continue", Some(Op::CONTINUE), Some(0), &[]),
    opcode(0x43, "foreach_start4", None, Some(0), &[U32]),
    opcode(0x44, "foreach_step4", None, Some(1), &[U32]),
    opcode(0x45, "beginCatch4", Some(Op::BEGIN_CATCH4), Some(0), &[U32]),
    opcode(0x46, "endCatch", Some(Op::END_CATCH), Some(0), &[]),
    opcode(0x47, "pushResult", Some(Op::PUSH_RESULT), Some(1), &[]),
    opcode(0x48, "pushReturnCode", Some(Op::PUSH_RETURN_CODE), Some(1), &[]),
    opcode(0x49, "streq", Some(Op::STR_EQ), Some(-1), &[]),
    opcode(0x4a, "strneq", Some(Op::STR_NEQ), Some(-1), &[]),
    opcode(0x4b, "strcmp", Some(Op::STR_CMP), Some(-1), &[]),
    opcode(0x4c, "strlen", Some(Op::STR_LEN), Some(0), &[]),
    opcode(0x4d, "strindex", Some(Op::STR_INDEX), Some(-1), &[]),
    opcode(0x4e, "strmatch", Some(Op::STR_MATCH), Some(-1), &[I8]),
    opcode(0x4f, "list", Some(Op::LIST), None, &[U32]),
    opcode(0x50, "listindex", Some(Op::LIST_INDEX), Some(-1), &[]),
    opcode(0x51, "listlength", Some(Op::LIST_LENGTH), Some(0), &[]),
    opcode(0x52, "appendScalar1", Some(Op::APPEND_SCALAR1), Some(0), &[U8]),
    opcode(0x53, "appendScalar4", Some(Op::APPEND_SCALAR4), Some(0), &[U32]),
    opcode(0x54, "appendArray1", Some(Op::APPEND_ARRAY1), Some(-1), &[U8]),
    opcode(0x55, "appendArray4", Some(Op::APPEND_ARRAY4), Some(-1), &[U32]),
    opcode(0x56, "appendArrayStk", Some(Op::APPEND_ARRAY_STK), Some(-2), &[]),
    opcode(0x57, "appendStk", Some(Op::APPEND_STK), Some(-1), &[]),
    opcode(0x58, "lappendScalar1", Some(Op::LAPPEND_SCALAR1), Some(0), &[U8]),
    opcode(0x59, "lappendScalar4", Some(Op::LAPPEND_SCALAR4), Some(0), &[U32]),
    opcode(0x5a, "lappendArray1", Some(Op::LAPPEND_ARRAY1), Some(-1), &[U8]),
    opcode(0x5b, "lappendArray4", Some(Op::LAPPEND_ARRAY4), Some(-1), &[U32]),
    opcode(0x5c, "lappendArrayStk", Some(Op::LAPPEND_ARRAY_STK), Some(-2), &[]),
    opcode(0x5d, "lappendStk", Some(Op::LAPPEND_STK), Some(-1), &[]),
    opcode(0x5e, "lindexMulti", Some(Op::LINDEX_MULTI), None, &[U32]),
    opcode(0x5f, "over", Some(Op::OVER), Some(1), &[U32]),
    opcode(0x60, "lsetList", Some(Op::LSET_LIST), Some(-2), &[]),
    opcode(0x61, "lsetFlat", Some(Op::LSET_FLAT), None, &[U32]),
    opcode(0x62, "contains", Some(Op::IRULE_CONTAINS), Some(-1), &[]),
    opcode(0x63, "starts_with", Some(Op::IRULE_STARTS_WITH), Some(-1), &[]),
    opcode(0x64, "ends_with", Some(Op::IRULE_ENDS_WITH), Some(-1), &[]),
    opcode(0x65, "matches_regex", Some(Op::IRULE_MATCHES_REGEX), Some(-1), &[]),
];

/// A version-specific TMM instruction encoding.
pub struct Encoding {
    opcodes: &'static [Opcode],
}

/// Native instruction encoding for BIG-IP TMM 21.1.0.1 build 0.0.26.
pub static BIGIP_21_1_0_1_0_0_26: Encoding = Encoding { opcodes: &OPCODES };

/// Decoded native instruction and its location in the input stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedInstruction {
    /// Offset of the opcode byte.
    pub pc: usize,
    opcode: &'static Opcode,
    operands: [i64; 2],
}

impl DecodedInstruction {
    /// Descriptor selected by the opcode byte.
    #[must_use]
    pub const fn opcode(&self) -> &'static Opcode {
        self.opcode
    }

    /// Inline operands in wire order, with signed values sign-extended.
    /// Branch displacements are relative to [`Self::pc`].
    #[must_use]
    pub fn operands(&self) -> &[i64] {
        &self.operands[..self.opcode.operands.len()]
    }
}

/// An instruction stream error and the byte offset where it occurred.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    /// Byte offset of the instruction.
    pub pc: usize,
    /// Reason decoding or encoding stopped.
    pub kind: ErrorKind,
}

/// Reason decoding or encoding stopped.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    /// Byte absent from the profile.
    UnknownOpcode(u8),
    /// Instruction extends beyond the input.
    Truncated,
    /// Internal operation has no direct native encoding.
    UnsupportedOp(Op),
    /// Operand count differs from the descriptor.
    OperandCount {
        /// Expected count.
        expected: usize,
        /// Supplied count.
        actual: usize,
    },
    /// Operand cannot be represented in its declared encoding.
    OperandOutOfRange {
        /// Zero-based operand position.
        index: usize,
        /// Supplied value.
        value: i64,
    },
    /// A symbolic operand could not be resolved as a branch destination.
    InvalidLabel(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TMM instruction at PC {}: ", self.pc)?;
        match &self.kind {
            ErrorKind::UnknownOpcode(byte) => write!(f, "unknown opcode 0x{byte:02x}"),
            ErrorKind::Truncated => f.write_str("truncated operands"),
            ErrorKind::UnsupportedOp(op) => write!(f, "{op} has no direct encoding"),
            ErrorKind::OperandCount { expected, actual } => {
                write!(f, "expected {expected} operands, got {actual}")
            }
            ErrorKind::OperandOutOfRange { index, value } => {
                write!(f, "operand {index} is out of range: {value}")
            }
            ErrorKind::InvalidLabel(label) => write!(f, "invalid branch label {label:?}"),
        }
    }
}

impl std::error::Error for Error {}

impl Encoding {
    /// Descriptors in opcode byte order.
    #[must_use]
    pub const fn opcodes(&self) -> &'static [Opcode] {
        self.opcodes
    }

    /// Look up a native opcode byte.
    #[must_use]
    pub fn opcode(&self, byte: u8) -> Option<&'static Opcode> {
        self.opcodes.get(usize::from(byte))
    }

    /// Find the native descriptor for an internal operation.
    #[must_use]
    pub fn for_op(&self, op: Op) -> Option<&'static Opcode> {
        let op = if op == Op::LNOT { Op::NOT } else { op };
        self.opcodes.iter().find(|entry| entry.op == Some(op))
    }

    /// Decode an instruction stream, including legacy instructions.
    ///
    /// # Errors
    ///
    /// Reports the PC of the first unknown opcode or truncated instruction.
    pub fn decode(&self, code: &[u8]) -> Result<Vec<DecodedInstruction>, Error> {
        let mut result = Vec::new();
        let mut pc = 0;
        while let Some(&byte) = code.get(pc) {
            let opcode = self.opcode(byte).ok_or(Error {
                pc,
                kind: ErrorKind::UnknownOpcode(byte),
            })?;
            let width = opcode.width();
            let mut remaining = code[pc + 1..].get(..width - 1).ok_or(Error {
                pc,
                kind: ErrorKind::Truncated,
            })?;
            let mut operands = [0; 2];
            for (&kind, value) in opcode.operands.iter().zip(&mut operands) {
                let (bytes, rest) = remaining.split_at(kind.width());
                *value = match kind {
                    I8 => i64::from(i8::from_be_bytes([bytes[0]])),
                    U8 => i64::from(bytes[0]),
                    I32 => i64::from(i32::from_be_bytes(bytes.try_into().expect("four bytes"))),
                    U32 => i64::from(u32::from_be_bytes(bytes.try_into().expect("four bytes"))),
                };
                remaining = rest;
            }
            result.push(DecodedInstruction {
                pc,
                opcode,
                operands,
            });
            pc += width;
        }
        Ok(result)
    }

    /// Encode a single native instruction by its wire ID.
    ///
    /// # Errors
    ///
    /// Rejects unknown opcode bytes and operands of the wrong count or range.
    pub fn encode_instruction(&self, byte: u8, operands: &[i64]) -> Result<Vec<u8>, Error> {
        let opcode = self.opcode(byte).ok_or(Error {
            pc: 0,
            kind: ErrorKind::UnknownOpcode(byte),
        })?;
        let mut code = Vec::with_capacity(opcode.width());
        check_operand_count(0, opcode, operands.len())?;
        append(&mut code, opcode, operands)?;
        Ok(code)
    }

    /// Encode a laid-out function's instruction stream using native opcode IDs.
    ///
    /// Literal and local references retain their indices in the input
    /// assembly. The caller supplies the associated tables and metadata.
    ///
    /// # Errors
    ///
    /// Reports the PC of the first unsupported operation, unresolved label,
    /// or operand of the wrong count or range.
    pub fn encode_function(&self, asm: &FunctionAsm) -> Result<Vec<u8>, Error> {
        let mut code = Vec::new();
        for instruction in &asm.instructions {
            let pc = code.len();
            let opcode = self.for_op(instruction.op).ok_or(Error {
                pc,
                kind: ErrorKind::UnsupportedOp(instruction.op),
            })?;
            let mut operands = [0; 2];
            check_operand_count(pc, opcode, instruction.operands.len())?;
            for (input, value) in instruction.operands.iter().zip(&mut operands) {
                *value = match input {
                    Operand::Imm(value) => i64::from(*value),
                    Operand::Label(label) => asm
                        .labels
                        .get(label)
                        .filter(|_| instruction.op.is_jump())
                        .and_then(|&target| i64::try_from(target).ok())
                        .and_then(|target| i64::try_from(pc).ok().map(|pc| target - pc))
                        .ok_or_else(|| Error {
                            pc,
                            kind: ErrorKind::InvalidLabel(label.clone()),
                        })?,
                };
            }
            append(&mut code, opcode, &operands[..opcode.operands.len()])?;
        }
        Ok(code)
    }
}

fn check_operand_count(pc: usize, opcode: &Opcode, actual: usize) -> Result<(), Error> {
    let expected = opcode.operands.len();
    if actual == expected {
        Ok(())
    } else {
        Err(Error {
            pc,
            kind: ErrorKind::OperandCount { expected, actual },
        })
    }
}

fn append(code: &mut Vec<u8>, opcode: &Opcode, operands: &[i64]) -> Result<(), Error> {
    let pc = code.len();
    code.push(opcode.byte);
    for (index, (&value, &kind)) in operands.iter().zip(opcode.operands).enumerate() {
        let checked = match kind {
            I8 => i8::try_from(value).map(|n| code.extend(n.to_be_bytes())),
            U8 => u8::try_from(value).map(|n| code.push(n)),
            I32 => i32::try_from(value).map(|n| code.extend(n.to_be_bytes())),
            U32 => u32::try_from(value).map(|n| code.extend(n.to_be_bytes())),
        };
        checked.map_err(|_| Error {
            pc,
            kind: ErrorKind::OperandOutOfRange { index, value },
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Instruction;

    #[test]
    fn all_native_bytes_round_trip() {
        let profile = &BIGIP_21_1_0_1_0_0_26;
        let mut code = Vec::new();
        let mut pcs = Vec::new();
        for byte in 0x00..=0x65 {
            let descriptor = profile.opcode(byte).unwrap();
            assert_eq!(descriptor.byte, byte);
            if let Some(op) = descriptor.op {
                assert_eq!(profile.for_op(op), Some(descriptor));
                assert_eq!(descriptor.width(), usize::from(op.size()), "{op}");
            }
            let operands: Vec<_> = descriptor
                .operands
                .iter()
                .map(|kind| match kind {
                    I8 => i64::from(i8::MIN),
                    I32 => i64::from(i32::MIN),
                    U8 => i64::from(u8::MAX),
                    U32 => i64::from(u32::MAX),
                })
                .collect();
            let encoded = profile.encode_instruction(byte, &operands).unwrap();
            pcs.push((code.len(), descriptor, operands));
            code.extend(encoded);
        }
        let decoded = profile.decode(&code).unwrap();
        assert_eq!(decoded.len(), pcs.len());
        for (instruction, (pc, descriptor, operands)) in decoded.into_iter().zip(pcs) {
            assert_eq!(instruction.pc, pc);
            assert_eq!(instruction.opcode(), descriptor);
            assert_eq!(instruction.operands(), operands);
        }
    }

    #[test]
    fn decodes_native_operands_and_errors_at_the_opcode_pc() {
        let profile = &BIGIP_21_1_0_1_0_0_26;
        let code = [
            0x02, 0x00, 0x00, 0x01, 0x00, 0x1d, 0x80, 0xff, 0x23, 0xff, 0xff, 0xff, 0xf8,
        ];
        let instructions = profile.decode(&code).unwrap();
        let observed: Vec<_> = instructions
            .iter()
            .map(|i| (i.pc, i.opcode().mnemonic, i.operands()))
            .collect();
        assert_eq!(
            observed,
            [
                (0, "push4", &[256][..]),
                (5, "incrScalar1Imm", &[128, -1]),
                (8, "jump4", &[-8])
            ]
        );
        assert_eq!(
            profile.decode(&[0x00, 0x66]),
            Err(Error {
                pc: 1,
                kind: ErrorKind::UnknownOpcode(0x66)
            })
        );
        assert_eq!(
            profile.decode(&code[..code.len() - 1]),
            Err(Error {
                pc: 8,
                kind: ErrorKind::Truncated
            })
        );
        assert_eq!(
            profile.encode_instruction(0x01, &[256]),
            Err(Error {
                pc: 0,
                kind: ErrorKind::OperandOutOfRange {
                    index: 0,
                    value: 256
                }
            })
        );
    }

    #[test]
    fn encodes_irules_comparisons_and_branches_from_assembly() {
        let profile = &BIGIP_21_1_0_1_0_0_26;
        let mut asm = FunctionAsm {
            instructions: vec![
                Instruction::new(Op::JUMP1, vec![Operand::Label("regex".into())]),
                Instruction::new(Op::IRULE_CONTAINS, vec![]),
                Instruction::new(Op::IRULE_STARTS_WITH, vec![]),
                Instruction::new(Op::IRULE_ENDS_WITH, vec![]),
                Instruction::new(Op::PUSH1, vec![Operand::Imm(0)]),
                Instruction::new(Op::LOAD_SCALAR_STK, vec![]),
                Instruction::new(Op::PUSH1, vec![Operand::Imm(11)]),
                Instruction::new(Op::IRULE_MATCHES_REGEX, vec![]),
            ],
            ..FunctionAsm::default()
        };
        asm.labels = crate::layout::resolve_layout(
            &mut asm.instructions,
            &std::collections::HashMap::from([("regex".into(), 4)]),
            crate::OperandEncoding::Narrow,
        );
        assert_eq!(
            profile.encode_function(&asm).unwrap(),
            [
                0x22, 0x05, 0x62, 0x63, 0x64, 0x01, 0x00, 0x0c, 0x01, 0x0b, 0x65
            ]
        );
        asm.instructions
            .push(Instruction::new(Op::IRULE_MATCHES_GLOB, vec![]));
        assert_eq!(
            profile.encode_function(&asm),
            Err(Error {
                pc: 11,
                kind: ErrorKind::UnsupportedOp(Op::IRULE_MATCHES_GLOB)
            })
        );
    }
}
