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

//! Bytecode artifact types for the Tcl 9 bytecode ("TCLVM") backend.
//!
//! The lean, `forbid(unsafe)` leaf crate that owns the shared bytecode
//! *artifact*: the opcode set ([`Op`], matching Tcl 9.0.2), the instruction
//! and assembly types ([`Instruction`], [`FunctionAsm`], [`ModuleAsm`]), the
//! interning tables ([`LiteralTable`], [`LocalVarTable`]), plus instruction
//! [`layout`] and disassembly [`format`].
//!
//! The compiler's emitter (`tcl_compiler::codegen`) produces these types and
//! re-exports them; the bytecode VM consumes them. Keeping them in a leaf crate
//! (whose only dependency is `tcl-syntax`, for [`BinOp`]/[`UnaryOp`]) lets the
//! VM depend on the artifact without pulling in the whole compiler.

pub mod cache;
pub mod format;
pub mod layout;
pub mod tmm;

use std::collections::HashMap;
use std::fmt;

use tcl_lexer::Span;
use tcl_syntax::expr::ast::{BinOp, UnaryOp};

/// Index sentinel for "end"-based Tcl index notation.
///
/// `end` → `INDEX_END`, `end-N` → `INDEX_END - N`.
pub const INDEX_END: i32 = -(1 << 30);

/// Convert a non-negative count or index to an `i32` bytecode operand.
///
/// Bytecode `Imm` operands are `i32`; call-site usage always comes from
/// `usize` counts (argument lists, indices, slot numbers) that cannot
/// plausibly exceed `i32::MAX` — a compiler invariant. A program that
/// does exceed this limit is malformed and panicking is the correct
/// outcome rather than silent truncation.
#[inline]
#[must_use]
pub fn bytecode_imm(n: usize) -> i32 {
    i32::try_from(n).expect("bytecode operand exceeds i32::MAX")
}

/// How far from [`INDEX_END`] an index immediate still reads as `end`-relative:
/// the VM reads one within the band as `end` plus its distance from
/// `INDEX_END`, and any other as the index it is.
pub const INDEX_END_BAND: i32 = 1 << 29;

/// The index immediate for `end` plus `offset`, `None` outside
/// [`INDEX_END_BAND`].
#[must_use]
pub fn end_relative_imm(offset: i64) -> Option<i32> {
    let offset = i32::try_from(offset)
        .ok()
        .filter(|offset| offset.unsigned_abs() < INDEX_END_BAND.unsigned_abs())?;
    Some(INDEX_END + offset)
}

/// `string is` class name → numeric index.
#[must_use]
pub fn str_class_id(name: &str) -> Option<u8> {
    Some(match name {
        "alnum" => 0,
        "alpha" => 1,
        "ascii" => 2,
        "control" => 3,
        "digit" => 4,
        "graph" => 5,
        "lower" => 6,
        "print" => 7,
        "punct" => 8,
        "space" => 9,
        "upper" => 10,
        "wordchar" => 11,
        "xdigit" => 12,
        _ => return None,
    })
}

/// Numeric index → `string is` class name.
#[must_use]
pub fn str_class_name(id: u8) -> Option<&'static str> {
    Some(match id {
        0 => "alnum",
        1 => "alpha",
        2 => "ascii",
        3 => "control",
        4 => "digit",
        5 => "graph",
        6 => "lower",
        7 => "print",
        8 => "punct",
        9 => "space",
        10 => "upper",
        11 => "wordchar",
        12 => "xdigit",
        _ => return None,
    })
}

/// The operand widths a release's compiler emits, which fix each
/// instruction's size and the name its disassembly gives it.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum OperandEncoding {
    /// The one-byte operand forms wherever an operand fits (Tcl 8.4–9.0).
    #[default]
    Narrow,
    /// The four-byte operand forms only, named without a width suffix
    /// (Tcl 9.1, whose `tclCompile.h` marks every one-byte form
    /// `DEPRECATED_OPCODE`).
    Wide,
}

impl OperandEncoding {
    /// The encoding `release`'s compiler emits.
    #[must_use]
    pub const fn for_release(release: tcl_dialect::TclVersion) -> Self {
        if release.emits_wide_instructions_only() {
            Self::Wide
        } else {
            Self::Narrow
        }
    }
}

/// Internal bytecode operations, modelled on Tcl 9.0.2.
///
/// Enum discriminants are implementation details. See [`tmm`] for TMM wire IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[allow(non_camel_case_types, missing_docs)]
pub enum Op {
    PUSH1,
    PUSH4,
    POP,
    DUP,
    LOAD_SCALAR1,
    LOAD_SCALAR4,
    STORE_SCALAR1,
    STORE_SCALAR4,
    INCR_SCALAR1,
    INCR_SCALAR1_IMM,
    INVOKE_STK1,
    INVOKE_STK4,
    EVAL_STK,
    EXPR_STK,
    JUMP1,
    JUMP4,
    JUMP_TRUE1,
    JUMP_TRUE4,
    JUMP_FALSE1,
    JUMP_FALSE4,
    ADD,
    SUB,
    MULT,
    DIV,
    MOD,
    EXPON,
    LSHIFT,
    RSHIFT,
    BITOR,
    BITXOR,
    BITAND,
    EQ,
    NEQ,
    LT,
    GT,
    LE,
    GE,
    STR_EQ,
    STR_NEQ,
    STR_CMP,
    STR_LT,
    STR_GT,
    STR_LE,
    STR_GE,
    STR_CONCAT1,
    STR_LEN,
    STR_INDEX,
    LIST,
    LIST_LENGTH,
    LIST_INDEX,
    LIST_INDEX_IMM,
    LIST_RANGE_IMM,
    LINDEX_MULTI,
    APPEND_SCALAR1,
    APPEND_SCALAR4,
    LAPPEND_SCALAR1,
    LAPPEND_SCALAR4,
    APPEND_ARRAY1,
    APPEND_ARRAY4,
    LAPPEND_ARRAY1,
    LAPPEND_ARRAY4,
    RETURN_IMM,
    DONE,
    START_CMD,
    BREAK,
    CONTINUE,
    BEGIN_CATCH4,
    END_CATCH,
    PUSH_RESULT,
    PUSH_RETURN_CODE,
    /// `returnCodeBranch` — pop a return code (1–5) and jump forward
    /// `2*code − 1` bytes past this instruction: the compiler lays a table of
    /// five 2-byte `jump1` stubs right after it, one per code, error first
    /// (C Tcl's `INST_RETURN_CODE_BRANCH`, the compiled `try` handler
    /// dispatch). A code outside `error..continue` lands on the fifth stub.
    RETURN_CODE_BRANCH,
    FOREACH_START,
    FOREACH_STEP,
    FOREACH_END,
    /// `foreach_start4 <aux>`: begin the loop of a release before 8.6 over the
    /// lists its [`Instruction::foreach_lists`] locals hold.
    FOREACH_START4,
    /// `foreach_step4 <aux>`: bind the next elements and push whether there
    /// were any.
    FOREACH_STEP4,
    /// `lmap_collect` — pop the top of stack and append it to the *collecting*
    /// `foreach`/`lmap` loop's VM-side accumulator (`ForeachState.accum`). Emitted
    /// on the body's fall-through path only (a `break`/`continue` redirect skips
    /// it), so the accumulator survives break/continue with the operand stack at a
    /// statement boundary. The paired `FOREACH_END` pushes `list(accum)` as the
    /// loop result. A real C Tcl 9.0 instruction (`lmap_collect`,
    /// `tclCompile.c`), though C keeps the accumulator in a temp local where the
    /// VM keeps it in the loop state.
    LMAP_COLLECT,
    /// `dictFirst <slot>` — begin iterating a dict (top of stack), storing the
    /// iterator state in local `<slot>`; pushes value, key, and a done flag
    /// (done on top). The C-Tcl compiled `dict for` / `dict map` primitive.
    DICT_FIRST,
    /// `dictNext <slot>` — advance the iterator in local `<slot>`; pushes the
    /// next value, key, and done flag.
    DICT_NEXT,
    /// `dictUpdateStart <dictSlot> <auxIdx>` — read the dict in local
    /// `<dictSlot>` and, for each key in the list on top of stack, store its
    /// value into the corresponding target local (from the out-of-band
    /// `dict_vars` list), unsetting the target when the key is absent. The key
    /// list stays on the stack for the paired `dictUpdateEnd`. C Tcl's compiled
    /// `dict update` prologue.
    DICT_UPDATE_START,
    /// `dictUpdateEnd <dictSlot> <auxIdx>` — pop the key list (top of stack) and
    /// write each target local (`dict_vars`) back into the dict in local
    /// `<dictSlot>` under its key, removing the key when its local is unset. C
    /// Tcl's compiled `dict update` epilogue.
    DICT_UPDATE_END,
    /// `dictExpand` — pop a key-path and a dict (path below, dict below that);
    /// create a local variable for every key of the (sub-)dict named by the
    /// path and push a "state" value (the snapshot key list) for the paired
    /// `dictRecombineImm`. C Tcl's compiled `dict with` prologue.
    DICT_EXPAND,
    /// `dictRecombineImm <dictSlot>` — pop a state value (top) and a key-path
    /// and write each state key's local back into the dict in local
    /// `<dictSlot>`, removing keys whose local was unset. C Tcl's compiled
    /// `dict with` epilogue.
    DICT_RECOMBINE_IMM,
    /// `dictRecombineStk` — [`DICT_RECOMBINE_IMM`](Op::DICT_RECOMBINE_IMM) with
    /// the dict variable's *name* taken from the stack (deepest of
    /// `varName path state`) rather than an LVT slot.
    DICT_RECOMBINE_STK,
    /// `dictGetDef <numKeys>` — like [`DICT_GET`](Op::DICT_GET) but with a
    /// default value on top of the keys: a key missing at any depth yields the
    /// default instead of an error (`dict getdef`/`dict getwithdefault`).
    DICT_GET_DEF,
    JUMP_TABLE,
    NOP,
    UMINUS,
    UPLUS,
    BITNOT,
    LNOT,
    NOT,
    LAND,
    LOR,
    LIST_IN,
    LIST_NOT_IN,
    STR_MAP,
    STR_FIND,
    STR_RFIND,
    STR_REPLACE,
    STR_TRIM,
    STR_TRIM_LEFT,
    STR_TRIM_RIGHT,
    STR_MATCH,
    STR_UPPER,
    STR_LOWER,
    STR_TITLE,
    STR_RANGE,
    STR_RANGE_IMM,
    STR_REVERSE,
    STR_REPEAT,
    REGEXP,
    STORE_STK,
    LOAD_STK,
    STORE_ARRAY_STK,
    LOAD_ARRAY_STK,
    /// `loadScalarStk` — load the scalar named by the popped name. C Tcl shares
    /// its `TEBCresume` case with `INST_LOAD_STK`; the compiler emits it for a
    /// name known not to carry an `(index)` part.
    LOAD_SCALAR_STK,
    /// `storeScalarStk` — store into the scalar named by the popped name (the
    /// `INST_STORE_STK` case in C Tcl, for an index-free name).
    STORE_SCALAR_STK,
    INCR_STK,
    INCR_STK_IMM,
    INCR_ARRAY_STK_IMM,
    /// `incrScalarStk` — increment the scalar named on the stack by the popped
    /// amount.
    INCR_SCALAR_STK,
    /// `incrScalarStkImm` — increment the scalar named on the stack by the
    /// 1-byte immediate.
    INCR_SCALAR_STK_IMM,
    /// `incrArray1` — increment the element (key on the stack) of the array in
    /// local `<slot>` by the popped amount.
    INCR_ARRAY1,
    /// `incrArray1Imm` — increment the element (key on the stack) of the array
    /// in local `<slot>` by the 1-byte immediate.
    INCR_ARRAY1_IMM,
    /// `incrArrayStk` — increment the array element named by the popped
    /// array-name/key pair by the popped amount.
    INCR_ARRAY_STK,
    APPEND_STK,
    LAPPEND_STK,
    /// `appendArrayStk` — string-append to the array element named by the
    /// popped array-name/key pair.
    APPEND_ARRAY_STK,
    /// `lappendArrayStk` — list-append to the array element named by the popped
    /// array-name/key pair.
    LAPPEND_ARRAY_STK,
    LAPPEND_LIST,
    LAPPEND_LIST_STK,
    LAPPEND_LIST_ARRAY_STK,
    STORE_ARRAY1,
    LOAD_ARRAY1,
    /// `storeArray4` — the 4-byte-slot form of `storeArray1` (arrays past slot
    /// 255).
    STORE_ARRAY4,
    /// `loadArray4` — the 4-byte-slot form of `loadArray1`.
    LOAD_ARRAY4,
    LAPPEND_LIST_ARRAY,
    ARRAY_EXISTS_IMM,
    /// `arrayExistsStk` — whether the variable named on the stack is an array.
    ARRAY_EXISTS_STK,
    /// `arrayMakeImm` — force local `<slot>` to be an array (`array set a {}`'s
    /// materialising half); a no-op when it already is one.
    ARRAY_MAKE_IMM,
    /// `arrayMakeStk` — force the variable named on the stack to be an array.
    ARRAY_MAKE_STK,
    UNSET_STK,
    UNSET_SCALAR,
    UNSET_ARRAY,
    /// `unsetArrayStk` — unset the array element named by the popped
    /// array-name/key pair; operand bit 0 is C's `TCL_LEAVE_ERR_MSG` (complain
    /// when absent).
    UNSET_ARRAY_STK,
    /// `existArray` — whether the element (key on the stack) of the array in
    /// local `<slot>` exists. Never errors.
    EXIST_ARRAY,
    /// `existArrayStk` — whether the array element named by the popped
    /// array-name/key pair exists. Never errors.
    EXIST_ARRAY_STK,
    /// `constImm` — define local `<slot>` as a constant holding the popped
    /// value (TIP 677). Re-defining an existing constant silently drops the
    /// value.
    CONST_IMM,
    /// `constStk` — define the variable named on the stack as a constant
    /// holding the popped value.
    CONST_STK,
    /// `variable` — link local `<slot>` to the namespace variable named by the
    /// popped (possibly qualified) name — the compiled `variable` command.
    VARIABLE,
    TAILCALL,
    CONCAT_STK,
    TRY_CVT_TO_NUMERIC,
    VERIFY_DICT,
    DICT_GET,
    DICT_EXISTS,
    INVOKE_REPLACE,
    EXIST_STK,
    EXIST_SCALAR,
    DICT_SET,
    DICT_UNSET,
    DICT_INCR_IMM,
    DICT_APPEND,
    DICT_LAPPEND,
    UPVAR,
    NSUPVAR,
    LREPLACE4,
    OVER,
    LSET_FLAT,
    LSET_LIST,
    LIST_CONCAT,
    PUSH_RETURN_OPTS,
    RETURN_STK,
    REVERSE,
    /// Tcl 9.1's `swap`: exchange the top two items.
    SWAP,
    /// Tcl 9.1's `dictPut`: replace `dict key value` on the stack by the
    /// dictionary with that entry.
    DICT_PUT,
    /// Tcl 9.1's `errorPrefixEq <n>`: whether the two lists on the stack agree
    /// in their first `n` elements, a missing one read as empty.
    ERROR_PREFIX_EQ,
    /// Tcl 9.1's `jumpTableNum`: pop an integer and jump to its entry of
    /// [`Instruction::jump_table`], or fall through when it has none.
    JUMP_TABLE_NUM,
    NUMERIC_TYPE,
    TRY_CVT_TO_BOOLEAN,
    STR_CLASS,
    SYNTAX,
    IRULE_CONTAINS,
    IRULE_STARTS_WITH,
    IRULE_ENDS_WITH,
    IRULE_EQUALS,
    IRULE_MATCHES_GLOB,
    IRULE_MATCHES_REGEX,
    /// `iruleMatches` — the F5 spelling `matches` for case-sensitive glob matching.
    IRULE_MATCHES,
    IRULE_WORD_AND,
    IRULE_WORD_OR,
    IRULE_WORD_NOT,
    EXPAND_START,
    EXPAND_STKTOP,
    INVOKE_EXPANDED,
    /// `expandDrop` — abandon the innermost in-progress `{*}` expansion,
    /// truncating the operand stack back to the depth its `EXPAND_START`
    /// recorded (C `INST_EXPAND_DROP`).
    EXPAND_DROP,
    /// `currentNamespace` — push the current namespace's fully-qualified name
    /// (`::` at global scope).
    CURRENT_NAMESPACE,
    /// `infoLevelNumber` — push the current call-frame depth (`info level`).
    INFO_LEVEL_NUM,
    /// `infoLevelArgs` — push the invoking words of the level popped from the
    /// stack (`info level $n`).
    INFO_LEVEL_ARGS,
    /// `resolveCmd` — push the fully-qualified name the popped command name
    /// resolves to, or the empty string when it resolves to nothing. Never
    /// errors.
    RESOLVE_CMD,
    /// `originCmd` — push the fully-qualified name of the origin (through the
    /// import chain) of the popped command name; errors when it names no
    /// command.
    ORIGIN_CMD,
    /// `clockRead <which>` — push a wall-clock reading: `0` clicks,
    /// `1` microseconds, `2` milliseconds, `3` seconds.
    CLOCK_READ,
    /// `yield` — suspend the running coroutine, yielding the value on top of
    /// the stack; the resume value replaces it. Outside a coroutine this is the
    /// error `yield can only be called in a coroutine` (C `INST_YIELD`).
    YIELD,
    /// `yieldToInvoke` — suspend the running coroutine and, once it is parked,
    /// run the command list on top of the stack in the *resuming* context; its
    /// result replaces the list (the `yieldto` builtin's handoff, C
    /// `INST_YIELD_TO_INVOKE`).
    YIELD_TO_INVOKE,
    /// `coroName` — push the fully-qualified name of the current coroutine's
    /// command, or the empty string outside a coroutine (C
    /// `INST_COROUTINE_NAME`).
    CORO_NAME,
    /// `tclooSelf` — push the current object's command name (`self` /
    /// `self object`). Outside a method: `self may only be called from inside a
    /// method` (C `INST_TCLOO_SELF`).
    TCLOO_SELF,
    /// `tclooClass` — pop an object's command name and push its class's command
    /// name (`info object class`, C `INST_TCLOO_CLASS`).
    TCLOO_CLASS,
    /// `tclooNamespace` — pop an object's command name and push its instance
    /// namespace (`info object namespace`, C `INST_TCLOO_NS`).
    TCLOO_NS,
    /// `tclooIsObject` — pop a name and push whether it names a `TclOO` object
    /// (`info object isa object`). Never errors (C `INST_TCLOO_IS_OBJECT`).
    TCLOO_IS_OBJECT,
    /// `tclooNext <numWords>` — invoke the next implementation on the method
    /// chain (`next`). The operand counts the words on the stack: the first is
    /// the `next` command word itself (C's `skip = 1`), the rest are the
    /// arguments (C `INST_TCLOO_NEXT`).
    TCLOO_NEXT,
    /// `tclooNextClass <numWords>` — [`TCLOO_NEXT`](Op::TCLOO_NEXT) for
    /// `nextto`: of the `numWords` stack words the first is the command word and
    /// the second names the class to resume from (C's `skip = 2`, C
    /// `INST_TCLOO_NEXT_CLASS`).
    TCLOO_NEXT_CLASS,
}

impl Op {
    /// Disassembly mnemonic.
    ///
    /// The opcode→mnemonic table is a flat 1:1 map partitioned into cohesive
    /// per-family helpers (stack/control, arithmetic, string, list/var,
    /// coroutine/`TclOO`, and the dict/misc remainder) so no single function
    /// carries the whole table. Each helper returns `Some` only for the opcodes
    /// it owns; exactly one helper matches each opcode. The
    /// `op_family_routing_and_size` test spot-checks every routing branch, so a
    /// newly added opcode that is not routed into a family helper is caught
    /// before it reaches the final `unreachable!`.
    #[must_use]
    pub const fn mnemonic(self) -> &'static str {
        if let Some(m) = self.mnemonic_core() {
            m
        } else if let Some(m) = self.mnemonic_arith() {
            m
        } else if let Some(m) = self.mnemonic_string() {
            m
        } else if let Some(m) = self.mnemonic_list_var() {
            m
        } else if let Some(m) = self.mnemonic_coro_oo() {
            m
        } else {
            self.mnemonic_dict_misc()
        }
    }

    /// Stack, control-flow and invocation mnemonics.
    /// The name a release whose compiler emits only the wide operand forms
    /// (Tcl 9.1) gives the instruction it emits in this one's place: the
    /// width suffix is gone, and the narrow forms are replaced by wide ones.
    #[must_use]
    pub const fn wide_mnemonic(self) -> &'static str {
        match self {
            Self::PUSH1 | Self::PUSH4 => "push",
            Self::INVOKE_STK1 | Self::INVOKE_STK4 => "invokeStk",
            Self::JUMP1 | Self::JUMP4 => "jump",
            Self::JUMP_TRUE1 | Self::JUMP_TRUE4 => "jumpTrue",
            Self::JUMP_FALSE1 | Self::JUMP_FALSE4 => "jumpFalse",
            Self::BEGIN_CATCH4 => "beginCatch",
            Self::RETURN_CODE_BRANCH => "returnCodeBranch1",
            Self::LREPLACE4 => "lreplace",
            Self::LOAD_SCALAR1 | Self::LOAD_SCALAR4 => "loadScalar",
            Self::STORE_SCALAR1 | Self::STORE_SCALAR4 => "storeScalar",
            Self::LOAD_ARRAY1 | Self::LOAD_ARRAY4 => "loadArray",
            Self::STORE_ARRAY1 | Self::STORE_ARRAY4 => "storeArray",
            Self::INCR_SCALAR1 => "incrScalar",
            Self::INCR_SCALAR1_IMM => "incrScalarImm",
            Self::INCR_ARRAY1 => "incrArray",
            Self::INCR_ARRAY1_IMM => "incrArrayImm",
            Self::APPEND_SCALAR1 | Self::APPEND_SCALAR4 => "appendScalar",
            Self::APPEND_ARRAY1 | Self::APPEND_ARRAY4 => "appendArray",
            Self::LAPPEND_SCALAR1 | Self::LAPPEND_SCALAR4 => "lappendScalar",
            Self::LAPPEND_ARRAY1 | Self::LAPPEND_ARRAY4 => "lappendArray",
            other => other.mnemonic(),
        }
    }

    const fn mnemonic_core(self) -> Option<&'static str> {
        Some(match self {
            Self::PUSH1 => "push1",
            Self::PUSH4 => "push4",
            Self::POP => "pop",
            Self::DUP => "dup",
            Self::INVOKE_STK1 => "invokeStk1",
            Self::INVOKE_STK4 => "invokeStk4",
            Self::EVAL_STK => "evalStk",
            Self::EXPR_STK => "exprStk",
            Self::JUMP1 => "jump1",
            Self::JUMP4 => "jump4",
            Self::JUMP_TRUE1 => "jumpTrue1",
            Self::JUMP_TRUE4 => "jumpTrue4",
            Self::JUMP_FALSE1 => "jumpFalse1",
            Self::JUMP_FALSE4 => "jumpFalse4",
            Self::JUMP_TABLE => "jumpTable",
            Self::RETURN_IMM => "returnImm",
            Self::DONE => "done",
            Self::START_CMD => "startCommand",
            Self::BREAK => "break",
            Self::CONTINUE => "continue",
            Self::BEGIN_CATCH4 => "beginCatch4",
            Self::END_CATCH => "endCatch",
            Self::PUSH_RESULT => "pushResult",
            Self::PUSH_RETURN_CODE => "pushReturnCode",
            Self::RETURN_CODE_BRANCH => "returnCodeBranch",
            Self::FOREACH_START => "foreach_start",
            Self::FOREACH_STEP => "foreach_step",
            Self::FOREACH_END => "foreach_end",
            Self::FOREACH_START4 => "foreach_start4",
            Self::FOREACH_STEP4 => "foreach_step4",
            Self::LMAP_COLLECT => "lmap_collect",
            Self::DICT_FIRST => "dictFirst",
            Self::DICT_NEXT => "dictNext",
            Self::DICT_UPDATE_START => "dictUpdateStart",
            Self::DICT_UPDATE_END => "dictUpdateEnd",
            Self::DICT_EXPAND => "dictExpand",
            Self::DICT_RECOMBINE_IMM => "dictRecombineImm",
            Self::NOP => "nop",
            Self::TAILCALL => "tailcall",
            Self::INVOKE_REPLACE => "invokeReplace",
            Self::EXPAND_START => "expandStart",
            Self::EXPAND_STKTOP => "expandStkTop",
            Self::INVOKE_EXPANDED => "invokeExpanded",
            Self::EXPAND_DROP => "expandDrop",
            Self::CURRENT_NAMESPACE => "currentNamespace",
            Self::INFO_LEVEL_NUM => "infoLevelNumber",
            Self::INFO_LEVEL_ARGS => "infoLevelArgs",
            Self::RESOLVE_CMD => "resolveCmd",
            Self::ORIGIN_CMD => "originCmd",
            Self::CLOCK_READ => "clockRead",
            _ => return None,
        })
    }

    /// Arithmetic, bitwise, comparison and logical mnemonics.
    const fn mnemonic_arith(self) -> Option<&'static str> {
        Some(match self {
            Self::ADD => "add",
            Self::SUB => "sub",
            Self::MULT => "mult",
            Self::DIV => "div",
            Self::MOD => "mod",
            Self::EXPON => "expon",
            Self::LSHIFT => "lshift",
            Self::RSHIFT => "rshift",
            Self::BITOR => "bitor",
            Self::BITXOR => "bitxor",
            Self::BITAND => "bitand",
            Self::EQ => "eq",
            Self::NEQ => "neq",
            Self::LT => "lt",
            Self::GT => "gt",
            Self::LE => "le",
            Self::GE => "ge",
            Self::UMINUS => "uminus",
            Self::UPLUS => "uplus",
            Self::BITNOT => "bitnot",
            Self::LNOT => "lnot",
            Self::NOT => "not",
            Self::LAND => "land",
            Self::LOR => "lor",
            Self::NUMERIC_TYPE => "numericType",
            Self::TRY_CVT_TO_NUMERIC => "tryCvtToNumeric",
            Self::TRY_CVT_TO_BOOLEAN => "tryCvtToBoolean",
            _ => return None,
        })
    }

    /// String-operation and iRule string-test mnemonics.
    const fn mnemonic_string(self) -> Option<&'static str> {
        Some(match self {
            Self::STR_EQ => "streq",
            Self::STR_NEQ => "strneq",
            Self::STR_CMP => "strcmp",
            Self::STR_LT => "strlt",
            Self::STR_GT => "strgt",
            Self::STR_LE => "strle",
            Self::STR_GE => "strge",
            Self::STR_CONCAT1 => "strcat",
            Self::STR_LEN => "strlen",
            Self::STR_INDEX => "strindex",
            Self::STR_MAP => "strmap",
            Self::STR_FIND => "strfind",
            Self::STR_RFIND => "strrfind",
            Self::STR_REPLACE => "strreplace",
            Self::STR_TRIM => "strtrim",
            Self::STR_TRIM_LEFT => "strtrimLeft",
            Self::STR_TRIM_RIGHT => "strtrimRight",
            Self::STR_MATCH => "strmatch",
            Self::STR_UPPER => "strcaseUpper",
            Self::STR_LOWER => "strcaseLower",
            Self::STR_TITLE => "strcaseTitle",
            Self::STR_RANGE => "strrange",
            Self::STR_RANGE_IMM => "strrangeImm",
            Self::STR_REVERSE => "strreverse",
            Self::STR_REPEAT => "strrepeat",
            Self::STR_CLASS => "strclass",
            Self::REGEXP => "regexp",
            Self::IRULE_CONTAINS => "iruleContains",
            Self::IRULE_STARTS_WITH => "iruleStartsWith",
            Self::IRULE_ENDS_WITH => "iruleEndsWith",
            Self::IRULE_EQUALS => "iruleEquals",
            Self::IRULE_MATCHES_GLOB => "iruleMatchesGlob",
            Self::IRULE_MATCHES_REGEX => "iruleMatchesRegex",
            Self::IRULE_MATCHES => "iruleMatches",
            Self::IRULE_WORD_AND => "iruleAnd",
            Self::IRULE_WORD_OR => "iruleOr",
            Self::IRULE_WORD_NOT => "iruleNot",
            _ => return None,
        })
    }

    /// List, scalar-variable and array mnemonics.
    const fn mnemonic_list_var(self) -> Option<&'static str> {
        Some(match self {
            Self::LIST => "list",
            Self::LIST_LENGTH => "listLength",
            Self::LIST_INDEX => "listIndex",
            Self::LIST_INDEX_IMM => "listIndexImm",
            Self::LIST_RANGE_IMM => "listRangeImm",
            Self::LINDEX_MULTI => "lindexMulti",
            Self::LIST_IN => "listIn",
            Self::LIST_NOT_IN => "listNotIn",
            Self::LIST_CONCAT => "listConcat",
            Self::LSET_FLAT => "lsetFlat",
            Self::LSET_LIST => "lsetList",
            Self::LREPLACE4 => "lreplace4",
            Self::LOAD_SCALAR1 => "loadScalar1",
            Self::LOAD_SCALAR4 => "loadScalar4",
            Self::STORE_SCALAR1 => "storeScalar1",
            Self::STORE_SCALAR4 => "storeScalar4",
            Self::INCR_SCALAR1 => "incrScalar1",
            Self::INCR_SCALAR1_IMM => "incrScalar1Imm",
            Self::APPEND_SCALAR1 => "appendScalar1",
            Self::APPEND_SCALAR4 => "appendScalar4",
            Self::LAPPEND_SCALAR1 => "lappendScalar1",
            Self::LAPPEND_SCALAR4 => "lappendScalar4",
            Self::EXIST_SCALAR => "existScalar",
            Self::UNSET_SCALAR => "unsetScalar",
            Self::APPEND_ARRAY1 => "appendArray1",
            Self::APPEND_ARRAY4 => "appendArray4",
            Self::LAPPEND_ARRAY1 => "lappendArray1",
            Self::LAPPEND_ARRAY4 => "lappendArray4",
            Self::STORE_ARRAY1 => "storeArray1",
            Self::LOAD_ARRAY1 => "loadArray1",
            Self::STORE_ARRAY4 => "storeArray4",
            Self::LOAD_ARRAY4 => "loadArray4",
            Self::INCR_ARRAY1 => "incrArray1",
            Self::INCR_ARRAY1_IMM => "incrArray1Imm",
            Self::LAPPEND_LIST_ARRAY => "lappendListArray",
            Self::ARRAY_EXISTS_IMM => "arrayExistsImm",
            Self::ARRAY_MAKE_IMM => "arrayMakeImm",
            Self::UNSET_ARRAY => "unsetArray",
            Self::EXIST_ARRAY => "existArray",
            Self::CONST_IMM => "constImm",
            _ => return None,
        })
    }

    /// Coroutine (`yield`/`yieldto`/`coroName`) and `TclOO` mnemonics.
    const fn mnemonic_coro_oo(self) -> Option<&'static str> {
        Some(match self {
            Self::YIELD => "yield",
            Self::YIELD_TO_INVOKE => "yieldToInvoke",
            Self::CORO_NAME => "coroName",
            Self::TCLOO_SELF => "tclooSelf",
            Self::TCLOO_CLASS => "tclooClass",
            Self::TCLOO_NS => "tclooNamespace",
            Self::TCLOO_IS_OBJECT => "tclooIsObject",
            Self::TCLOO_NEXT => "tclooNext",
            Self::TCLOO_NEXT_CLASS => "tclooNextClass",
            _ => return None,
        })
    }

    /// Stack-variable, dict, upvar and remaining mnemonics.
    const fn mnemonic_dict_misc(self) -> &'static str {
        match self {
            Self::STORE_STK => "storeStk",
            Self::LOAD_STK => "loadStk",
            Self::STORE_SCALAR_STK => "storeScalarStk",
            Self::LOAD_SCALAR_STK => "loadScalarStk",
            Self::STORE_ARRAY_STK => "storeArrayStk",
            Self::LOAD_ARRAY_STK => "loadArrayStk",
            Self::INCR_STK => "incrStk",
            Self::INCR_STK_IMM => "incrStkImm",
            Self::INCR_ARRAY_STK_IMM => "incrArrayStkImm",
            Self::INCR_SCALAR_STK => "incrScalarStk",
            Self::INCR_SCALAR_STK_IMM => "incrScalarStkImm",
            Self::INCR_ARRAY_STK => "incrArrayStk",
            Self::APPEND_STK => "appendStk",
            Self::LAPPEND_STK => "lappendStk",
            Self::APPEND_ARRAY_STK => "appendArrayStk",
            Self::LAPPEND_ARRAY_STK => "lappendArrayStk",
            Self::LAPPEND_LIST => "lappendList",
            Self::LAPPEND_LIST_STK => "lappendListStk",
            Self::LAPPEND_LIST_ARRAY_STK => "lappendListArrayStk",
            Self::UNSET_STK => "unsetStk",
            Self::UNSET_ARRAY_STK => "unsetArrayStk",
            Self::CONCAT_STK => "concatStk",
            Self::EXIST_STK => "existStk",
            Self::EXIST_ARRAY_STK => "existArrayStk",
            Self::ARRAY_EXISTS_STK => "arrayExistsStk",
            Self::ARRAY_MAKE_STK => "arrayMakeStk",
            Self::CONST_STK => "constStk",
            Self::RETURN_STK => "returnStk",
            Self::VERIFY_DICT => "verifyDict",
            Self::DICT_GET => "dictGet",
            Self::DICT_GET_DEF => "dictGetDef",
            Self::DICT_EXISTS => "dictExists",
            Self::DICT_SET => "dictSet",
            Self::DICT_UNSET => "dictUnset",
            Self::DICT_INCR_IMM => "dictIncrImm",
            Self::DICT_APPEND => "dictAppend",
            Self::DICT_LAPPEND => "dictLappend",
            Self::DICT_RECOMBINE_STK => "dictRecombineStk",
            Self::UPVAR => "upvar",
            Self::NSUPVAR => "nsupvar",
            Self::VARIABLE => "variable",
            Self::OVER => "over",
            Self::REVERSE => "reverse",
            Self::SWAP => "swap",
            Self::DICT_PUT => "dictPut",
            Self::ERROR_PREFIX_EQ => "errorPrefixEq",
            Self::JUMP_TABLE_NUM => "jumpTableNum",
            Self::PUSH_RETURN_OPTS => "pushReturnOpts",
            Self::SYNTAX => "syntax",
            // Every other opcode is routed into a family helper above; the
            // `opcode_family_partition_total` test proves this by construction.
            _ => unreachable!(),
        }
    }

    /// The index of the operand that is an LVT slot, where there is one.
    #[must_use]
    pub const fn slot_operand(self) -> Option<usize> {
        match self {
            Self::DICT_SET
            | Self::DICT_UNSET
            | Self::DICT_INCR_IMM
            | Self::UNSET_SCALAR
            | Self::UNSET_ARRAY => Some(1),
            _ if self.is_lvt_op() => Some(0),
            _ => None,
        }
    }

    /// Whether this opcode takes an LVT (local variable table) operand.
    #[must_use]
    pub const fn is_lvt_op(self) -> bool {
        matches!(
            self,
            Self::LOAD_SCALAR1
                | Self::LOAD_SCALAR4
                | Self::STORE_SCALAR1
                | Self::STORE_SCALAR4
                | Self::INCR_SCALAR1
                | Self::INCR_SCALAR1_IMM
                | Self::APPEND_SCALAR1
                | Self::APPEND_SCALAR4
                | Self::LAPPEND_SCALAR1
                | Self::LAPPEND_SCALAR4
                | Self::APPEND_ARRAY1
                | Self::APPEND_ARRAY4
                | Self::LAPPEND_ARRAY1
                | Self::LAPPEND_ARRAY4
                | Self::LAPPEND_LIST
                | Self::STORE_ARRAY1
                | Self::LOAD_ARRAY1
                | Self::STORE_ARRAY4
                | Self::LOAD_ARRAY4
                | Self::INCR_ARRAY1
                | Self::INCR_ARRAY1_IMM
                | Self::LAPPEND_LIST_ARRAY
                | Self::ARRAY_EXISTS_IMM
                | Self::ARRAY_MAKE_IMM
                | Self::EXIST_SCALAR
                | Self::EXIST_ARRAY
                | Self::CONST_IMM
                | Self::DICT_APPEND
                | Self::DICT_LAPPEND
                | Self::DICT_FIRST
                | Self::DICT_NEXT
                | Self::DICT_UPDATE_START
                | Self::DICT_UPDATE_END
                | Self::DICT_RECOMBINE_IMM
                | Self::UPVAR
                | Self::NSUPVAR
                | Self::VARIABLE
        )
    }

    /// Whether this opcode is a jump instruction.
    #[must_use]
    pub const fn is_jump(self) -> bool {
        matches!(
            self,
            Self::JUMP1
                | Self::JUMP4
                | Self::JUMP_TRUE1
                | Self::JUMP_TRUE4
                | Self::JUMP_FALSE1
                | Self::JUMP_FALSE4
        )
    }

    /// True for opcodes encoded as a bare byte with no operands (size 1).
    ///
    /// This is by far the largest size class, so it lives in its own helper to
    /// keep [`Op::size`] small, and is itself split in two — value/control ops
    /// and data-access ops — so neither match outgrows the crate's
    /// function-length limit. The three together still match every opcode and
    /// are covered by `opcode_family_partition_total`.
    #[must_use]
    pub const fn is_one_byte(self) -> bool {
        self.is_one_byte_value() || self.is_one_byte_access()
    }

    /// The operand-free arithmetic, comparison, coercion and stack/control
    /// opcodes — half of [`Op::is_one_byte`].
    const fn is_one_byte_value(self) -> bool {
        matches!(
            self,
            Self::POP
                | Self::DUP
                | Self::EVAL_STK
                | Self::EXPR_STK
                | Self::ADD
                | Self::SUB
                | Self::MULT
                | Self::DIV
                | Self::MOD
                | Self::EXPON
                | Self::LSHIFT
                | Self::RSHIFT
                | Self::BITOR
                | Self::BITXOR
                | Self::BITAND
                | Self::EQ
                | Self::NEQ
                | Self::LT
                | Self::GT
                | Self::LE
                | Self::GE
                | Self::UMINUS
                | Self::UPLUS
                | Self::BITNOT
                | Self::LNOT
                | Self::NOT
                | Self::LAND
                | Self::LOR
                | Self::NUMERIC_TYPE
                | Self::TRY_CVT_TO_NUMERIC
                | Self::TRY_CVT_TO_BOOLEAN
                | Self::DONE
                | Self::BREAK
                | Self::CONTINUE
                | Self::END_CATCH
                | Self::PUSH_RESULT
                | Self::PUSH_RETURN_CODE
                | Self::RETURN_CODE_BRANCH
                | Self::PUSH_RETURN_OPTS
                | Self::RETURN_STK
                | Self::SWAP
                | Self::DICT_PUT
                | Self::FOREACH_STEP
                | Self::FOREACH_END
                | Self::LMAP_COLLECT
                | Self::NOP
                | Self::EXPAND_START
                | Self::INVOKE_EXPANDED
                | Self::EXPAND_DROP
                | Self::YIELD
                | Self::YIELD_TO_INVOKE
                | Self::CORO_NAME
        )
    }

    /// The operand-free string, list, variable, dict and introspection opcodes
    /// — the other half of [`Op::is_one_byte`].
    const fn is_one_byte_access(self) -> bool {
        matches!(
            self,
            Self::STR_EQ
                | Self::STR_NEQ
                | Self::STR_CMP
                | Self::STR_LT
                | Self::STR_GT
                | Self::STR_LE
                | Self::STR_GE
                | Self::STR_LEN
                | Self::STR_INDEX
                | Self::STR_MAP
                | Self::STR_FIND
                | Self::STR_RFIND
                | Self::STR_REPLACE
                | Self::STR_TRIM
                | Self::STR_TRIM_LEFT
                | Self::STR_TRIM_RIGHT
                | Self::STR_UPPER
                | Self::STR_LOWER
                | Self::STR_TITLE
                | Self::STR_RANGE
                | Self::STR_REVERSE
                | Self::STR_REPEAT
                | Self::IRULE_CONTAINS
                | Self::IRULE_STARTS_WITH
                | Self::IRULE_ENDS_WITH
                | Self::IRULE_EQUALS
                | Self::IRULE_MATCHES_GLOB
                | Self::IRULE_MATCHES_REGEX
                | Self::IRULE_MATCHES
                | Self::IRULE_WORD_AND
                | Self::IRULE_WORD_OR
                | Self::IRULE_WORD_NOT
                | Self::LIST_LENGTH
                | Self::LIST_INDEX
                | Self::LIST_IN
                | Self::LIST_NOT_IN
                | Self::LIST_CONCAT
                | Self::LSET_LIST
                | Self::STORE_STK
                | Self::LOAD_STK
                | Self::STORE_SCALAR_STK
                | Self::LOAD_SCALAR_STK
                | Self::STORE_ARRAY_STK
                | Self::LOAD_ARRAY_STK
                | Self::INCR_STK
                | Self::INCR_SCALAR_STK
                | Self::INCR_ARRAY_STK
                | Self::APPEND_STK
                | Self::LAPPEND_STK
                | Self::APPEND_ARRAY_STK
                | Self::LAPPEND_ARRAY_STK
                | Self::LAPPEND_LIST_STK
                | Self::LAPPEND_LIST_ARRAY_STK
                | Self::EXIST_STK
                | Self::EXIST_ARRAY_STK
                | Self::ARRAY_EXISTS_STK
                | Self::ARRAY_MAKE_STK
                | Self::CONST_STK
                | Self::VERIFY_DICT
                | Self::DICT_EXPAND
                | Self::DICT_RECOMBINE_STK
                | Self::CURRENT_NAMESPACE
                | Self::INFO_LEVEL_NUM
                | Self::INFO_LEVEL_ARGS
                | Self::RESOLVE_CMD
                | Self::ORIGIN_CMD
                | Self::TCLOO_SELF
                | Self::TCLOO_CLASS
                | Self::TCLOO_NS
                | Self::TCLOO_IS_OBJECT
        )
    }

    /// Instruction size in bytes under `encoding`. Wide, each one-byte
    /// operand form takes its four-byte twin's size: Tcl 9.1's `push`,
    /// `invokeStk`, `jump*`, `loadScalar`/`storeScalar`, the array, `append`
    /// and `lappend` forms, `tailcall` and `tclooNext*` are 5 bytes, and its
    /// `incrScalarImm`/`incrArrayImm` 6 (`tclCompile.c` `tclInstructionTable`).
    #[must_use]
    pub const fn encoded_size(self, encoding: OperandEncoding) -> u8 {
        if matches!(encoding, OperandEncoding::Narrow) {
            return self.size();
        }
        match self {
            Self::PUSH1
            | Self::LOAD_SCALAR1
            | Self::STORE_SCALAR1
            | Self::INCR_SCALAR1
            | Self::INVOKE_STK1
            | Self::JUMP1
            | Self::JUMP_TRUE1
            | Self::JUMP_FALSE1
            | Self::APPEND_SCALAR1
            | Self::LAPPEND_SCALAR1
            | Self::APPEND_ARRAY1
            | Self::LAPPEND_ARRAY1
            | Self::STORE_ARRAY1
            | Self::LOAD_ARRAY1
            | Self::INCR_ARRAY1
            | Self::TAILCALL
            | Self::TCLOO_NEXT
            | Self::TCLOO_NEXT_CLASS => 5,
            Self::INCR_SCALAR1_IMM | Self::INCR_ARRAY1_IMM => 6,
            other => other.size(),
        }
    }

    /// Disassembly mnemonic under `encoding`.
    #[must_use]
    pub const fn encoded_mnemonic(self, encoding: OperandEncoding) -> &'static str {
        match encoding {
            OperandEncoding::Narrow => self.mnemonic(),
            OperandEncoding::Wide => self.wide_mnemonic(),
        }
    }

    /// Instruction size in bytes (opcode + operands).
    ///
    /// Opcodes are grouped by size class. The single-byte class (the largest)
    /// is delegated to [`Op::is_one_byte`]; the remaining classes are matched
    /// here. The `opcode_family_partition_total` test exhaustively matches
    /// every variant, so a newly added opcode missing from both this match and
    /// `is_one_byte` is caught at test-compile time before the `unreachable!`.
    #[must_use]
    pub const fn size(self) -> u8 {
        if self.is_one_byte() {
            return 1;
        }
        match self {
            // 2-byte: opcode + 1-byte operand
            Self::PUSH1
            | Self::LOAD_SCALAR1
            | Self::STORE_SCALAR1
            | Self::INCR_SCALAR1
            | Self::INVOKE_STK1
            | Self::JUMP1
            | Self::JUMP_TRUE1
            | Self::JUMP_FALSE1
            | Self::STR_CONCAT1
            | Self::APPEND_SCALAR1
            | Self::LAPPEND_SCALAR1
            | Self::APPEND_ARRAY1
            | Self::LAPPEND_ARRAY1
            | Self::STORE_ARRAY1
            | Self::LOAD_ARRAY1
            | Self::INCR_ARRAY1
            | Self::INCR_STK_IMM
            | Self::INCR_SCALAR_STK_IMM
            | Self::INCR_ARRAY_STK_IMM
            | Self::UNSET_STK
            | Self::UNSET_ARRAY_STK
            | Self::TAILCALL
            | Self::STR_MATCH
            | Self::REGEXP
            | Self::CLOCK_READ
            | Self::TCLOO_NEXT
            | Self::TCLOO_NEXT_CLASS
            | Self::STR_CLASS => 2,

            // 3-byte: opcode + 2 1-byte operands
            Self::INCR_SCALAR1_IMM | Self::INCR_ARRAY1_IMM => 3,

            // 5-byte: opcode + 4-byte operand
            Self::PUSH4
            | Self::LOAD_SCALAR4
            | Self::STORE_SCALAR4
            | Self::INVOKE_STK4
            | Self::JUMP4
            | Self::JUMP_TRUE4
            | Self::JUMP_FALSE4
            | Self::LIST
            | Self::LIST_INDEX_IMM
            | Self::LINDEX_MULTI
            | Self::BEGIN_CATCH4
            | Self::FOREACH_START
            | Self::FOREACH_START4
            | Self::FOREACH_STEP4
            | Self::DICT_FIRST
            | Self::DICT_NEXT
            | Self::DICT_RECOMBINE_IMM
            | Self::JUMP_TABLE
            | Self::JUMP_TABLE_NUM
            | Self::ERROR_PREFIX_EQ
            | Self::LAPPEND_LIST
            | Self::APPEND_SCALAR4
            | Self::LAPPEND_SCALAR4
            | Self::APPEND_ARRAY4
            | Self::LAPPEND_ARRAY4
            | Self::STORE_ARRAY4
            | Self::LOAD_ARRAY4
            | Self::LAPPEND_LIST_ARRAY
            | Self::ARRAY_EXISTS_IMM
            | Self::ARRAY_MAKE_IMM
            | Self::CONCAT_STK
            | Self::DICT_GET
            | Self::DICT_GET_DEF
            | Self::DICT_EXISTS
            | Self::EXIST_SCALAR
            | Self::EXIST_ARRAY
            | Self::CONST_IMM
            | Self::DICT_APPEND
            | Self::DICT_LAPPEND
            | Self::UPVAR
            | Self::NSUPVAR
            | Self::VARIABLE
            | Self::LSET_FLAT
            | Self::REVERSE
            | Self::OVER
            | Self::EXPAND_STKTOP => 5,

            // 6-byte
            Self::INVOKE_REPLACE | Self::LREPLACE4 | Self::UNSET_SCALAR | Self::UNSET_ARRAY => 6,

            // 9-byte: opcode + 2× 4-byte operands
            Self::LIST_RANGE_IMM
            | Self::STR_RANGE_IMM
            | Self::RETURN_IMM
            | Self::START_CMD
            | Self::SYNTAX
            | Self::DICT_SET
            | Self::DICT_UNSET
            | Self::DICT_INCR_IMM
            | Self::DICT_UPDATE_START
            | Self::DICT_UPDATE_END => 9,

            // All remaining opcodes are single-byte, handled above by the
            // early return; `opcode_family_partition_total` proves this.
            _ => unreachable!(),
        }
    }

    /// Map a [`BinOp`] to its bytecode opcode.
    #[must_use]
    pub fn from_binop(op: BinOp) -> Option<Self> {
        Some(match op {
            BinOp::Add => Self::ADD,
            BinOp::Sub => Self::SUB,
            BinOp::Mul => Self::MULT,
            BinOp::Div => Self::DIV,
            BinOp::Mod => Self::MOD,
            BinOp::Pow => Self::EXPON,
            BinOp::LShift => Self::LSHIFT,
            BinOp::RShift => Self::RSHIFT,
            BinOp::BitAnd => Self::BITAND,
            BinOp::BitOr => Self::BITOR,
            BinOp::BitXor => Self::BITXOR,
            BinOp::And => Self::LAND,
            BinOp::Or => Self::LOR,
            BinOp::Eq => Self::EQ,
            BinOp::Ne => Self::NEQ,
            BinOp::Lt => Self::LT,
            BinOp::Gt => Self::GT,
            BinOp::Le => Self::LE,
            BinOp::Ge => Self::GE,
            BinOp::StrEq => Self::STR_EQ,
            BinOp::StrNe => Self::STR_NEQ,
            BinOp::StrLt => Self::STR_LT,
            BinOp::StrGt => Self::STR_GT,
            BinOp::StrLe => Self::STR_LE,
            BinOp::StrGe => Self::STR_GE,
            BinOp::In => Self::LIST_IN,
            BinOp::Ni => Self::LIST_NOT_IN,
            BinOp::WordAnd => Self::IRULE_WORD_AND,
            BinOp::WordOr => Self::IRULE_WORD_OR,
            BinOp::Contains => Self::IRULE_CONTAINS,
            BinOp::StartsWith => Self::IRULE_STARTS_WITH,
            BinOp::EndsWith => Self::IRULE_ENDS_WITH,
            BinOp::StrEquals => Self::IRULE_EQUALS,
            BinOp::MatchesGlob => Self::IRULE_MATCHES_GLOB,
            BinOp::MatchesRegex => Self::IRULE_MATCHES_REGEX,
            BinOp::Matches => Self::IRULE_MATCHES,
        })
    }

    /// Map a [`UnaryOp`] to its bytecode opcode.
    #[must_use]
    pub fn from_unaryop(op: UnaryOp) -> Option<Self> {
        Some(match op {
            UnaryOp::Neg => Self::UMINUS,
            UnaryOp::Pos => Self::UPLUS,
            UnaryOp::BitNot => Self::BITNOT,
            UnaryOp::Not => Self::NOT,
            UnaryOp::WordNot => Self::IRULE_WORD_NOT,
        })
    }
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.mnemonic())
    }
}

// Instruction operand

/// An instruction operand: either an immediate integer or a label reference.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Operand {
    /// Integer immediate (literal index, LVT slot, jump offset, etc.).
    Imm(i32),
    /// Symbolic label reference (resolved during layout).
    Label(String),
}

/// Runtime ingredients for a TIP 348 `INNER` context that cannot be
/// reconstructed from source text after lowering.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ErrorStackContext {
    /// Build `{head <runtime-result>}` for TIP 348 while using the failing
    /// command itself, rather than its containing lowered instruction, for
    /// `errorInfo`.
    CommandResult {
        head: String,
        error_info_command: String,
    },
}

/// The command C's `TclLogCommandInfo` names: the command's source up to its
/// terminator, trailing whitespace included, and for an instruction lowered
/// from a command substitution the command inside the brackets.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ErrorInfoCommand {
    pub text: String,
    pub line: u32,
    /// Where it is, in bytes from the start of its statement, or 0 where that
    /// is not known.
    pub offset: u32,
    /// Names a command inside a substitution, so an enclosing substitution
    /// keeps it.
    pub nested: bool,
    /// For a substitution in a statement the release evaluates without
    /// compiling it, the commands C's `TclEvalEx` logs after this one as the
    /// error leaves each enclosing substitution: innermost first, ending with
    /// the statement. Empty for compiled code, which logs only the innermost.
    pub enclosing: Vec<(String, u32)>,
}

/// Where an error an instruction raises comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ErrorOrigin {
    #[default]
    Execution,
    /// An operation of a constant `expr` subexpression C folds at compile
    /// time: the error is the fold's failure, so `errorInfo` already holds
    /// the message when the command is logged.
    ConstantFold,
}

impl Instruction {
    /// The command text and line `errorInfo` logs for this instruction.
    #[must_use]
    pub fn error_info_text(&self) -> (&str, u32) {
        self.error_info_command.as_ref().map_or(
            (self.source_cmd_text.as_str(), self.source_line),
            |command| (command.text.as_str(), command.line),
        )
    }

    /// The commands logged after [`Self::error_info_text`]'s
    /// ([`ErrorInfoCommand::enclosing`]).
    #[must_use]
    pub fn error_info_enclosing(&self) -> &[(String, u32)] {
        self.error_info_command
            .as_ref()
            .map_or(&[], |command| command.enclosing.as_slice())
    }
}

// Instruction

/// Whether an instruction begins an executable source command.
///
/// This is a typed execution fact rather than a diagnostic-text transition:
/// nested inline commands can retain an enclosing command's source metadata
/// without becoming a replay boundary for that enclosing command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum SourceCommandBoundary {
    /// The instruction does not begin a new source command.
    #[default]
    None,
    /// The instruction begins a source command and may be replayed from here.
    Start,
    /// A nested `START_CMD` consumes an inline command and may replay it after
    /// command-table mutation, without becoming the owner of the enclosing
    /// source command's diagnostic span or continuation.
    InlineReplay,
}

impl SourceCommandBoundary {
    /// Whether this instruction starts a source command.
    #[must_use]
    pub const fn is_start(self) -> bool {
        matches!(self, Self::Start)
    }

    /// Whether this is a nested replay boundary that peephole passes must
    /// preserve even when the surrounding top-level function has no generic
    /// invoke.
    #[must_use]
    pub const fn is_inline_replay(self) -> bool {
        matches!(self, Self::InlineReplay)
    }
}

impl From<bool> for SourceCommandBoundary {
    fn from(is_start: bool) -> Self {
        if is_start { Self::Start } else { Self::None }
    }
}

/// A single bytecode instruction (labels unresolved until layout).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Instruction {
    /// Opcode.
    pub op: Op,
    /// Operands.
    pub operands: Vec<Operand>,
    /// Human-readable comment for disassembly.
    pub comment: String,
    /// Byte offset (filled by the layout pass; -1 before layout).
    pub offset: i32,
    /// Pattern → label map for `JUMP_TABLE`, completion code → label for
    /// `JUMP_TABLE_NUM`.
    pub jump_table: Option<HashMap<String, String>>,
    /// Where the command that begins here ends, for one whose `startCommand`
    /// was dropped: the label the marker held.
    pub command_end: Option<String>,
    /// 1-based source line for `errorInfo`.
    pub source_line: u32,
    /// Original command text for `errorInfo`.
    pub source_cmd_text: String,
    /// The source line of a nested script or substituting word, counted like
    /// [`Self::source_line`]. A generic compiled invoke records the script a
    /// `catch` runs, or its last argument for the loops that run that word as
    /// their body. Zero when the site is unavailable.
    #[serde(rename = "substitution_line")]
    pub nested_script_line: u32,
    /// The line, counted within its expression, of the operand this instruction
    /// evaluates, where the release evaluates the expression as code of its
    /// own: its commands then run an `info frame` level down. Zero elsewhere.
    pub expression_line: u32,
    /// Runtime-only recipe for structured error-stack logging.
    pub error_stack_context: Option<ErrorStackContext>,
    /// The command `errorInfo` names for this instruction where C's differs
    /// from [`Self::source_cmd_text`], which stays the replayable statement.
    pub error_info_command: Option<ErrorInfoCommand>,
    /// Whether an error raised here is a compile-time fold failure in C.
    pub error_origin: ErrorOrigin,
    /// Canonical unrooted constructed namespace in which
    /// [`Self::source_cmd_text`] resolves when this instruction is an
    /// executable command boundary. Empty denotes the global namespace.
    ///
    /// This is compiler provenance, not the VM activation's current
    /// namespace: executable inlining may copy a namespaced command into a
    /// caller whose frame resolves commands somewhere else.
    pub source_command_namespace: String,
    /// This instruction begins an executable IR/source command. The VM uses
    /// this explicit compiler fact to find deoptimisation continuations;
    /// diagnostic span/text transitions are not execution boundaries because
    /// inline catch/try machinery may retain an enclosing command's metadata.
    /// A nested inline `START_CMD` uses [`SourceCommandBoundary::InlineReplay`]
    /// and its own opcode continuation; an outer source command's `START_CMD`
    /// carries [`SourceCommandBoundary::Start`].
    pub source_command_boundary: SourceCommandBoundary,
    /// Completion-option scope entered before this instruction executes.
    /// Structured control commands use this out-of-band semantic marker where
    /// their Tcl bytecode has no result-options opcode of its own.
    pub completion_option_scope: Option<tcl_runtime_api::completion_options::ActivationOptionScope>,
    /// Byte span of the source construct this instruction was lowered
    /// from, when known. `None` for synthetic instructions with no
    /// direct source (loop-result pushes, fallthrough jumps, padding
    /// NOPs). Stamped at emission time from `CodegenCtx::current_span`;
    /// the explorer maps it to a line:col `range` for click-to-source.
    #[serde(with = "cache::span")]
    pub source_span: Option<Span>,
    /// Loop-variable groups for `FOREACH_START`/`lmap` only — the analogue of
    /// C Tcl's `ForeachInfo.varLists` (`tclExecute.c` `INST_FOREACH_*`). One
    /// inner `Vec<String>` per iterator group; the value lists are pushed on the
    /// stack before the opcode. Not rendered in disassembly (keeps identity
    /// stable).
    pub foreach_vars: Option<Vec<Vec<String>>>,
    /// `FOREACH_START` only: this is a *collecting* loop (`lmap`), so the VM
    /// initialises a per-loop accumulator that `LMAP_COLLECT` appends to and the
    /// paired `FOREACH_END` materialises as `list(accum)`. Carried out-of-band
    /// alongside `foreach_vars` so the 5-byte operand form and disassembly stay
    /// byte-stable. `false` for a plain `foreach` and every other opcode.
    pub foreach_collect: bool,
    /// `FOREACH_START4` only: the locals that hold the value list of each group.
    pub foreach_lists: Vec<String>,
    /// Target variable names for `DICT_UPDATE_START`/`DICT_UPDATE_END` only — the
    /// analogue of C Tcl's `DictUpdateInfo.varIndices`. One name per key in the
    /// key list on the stack; the VM stores/reads each named local. Carried
    /// out-of-band (like `foreach_vars`) so the 9-byte on-disk operand form and
    /// disassembly stay byte-stable. `None` for every other opcode.
    pub dict_vars: Option<Vec<String>>,
    /// `PUSH1`/`PUSH4` only: how the VM pushes the literal ([`LiteralRep`]).
    /// Carried out-of-band so the literal pool and disassembly stay
    /// byte-stable.
    pub literal_rep: LiteralRep,
    /// `PUSH1`/`PUSH4` only: how the emulated release evaluates the command
    /// the word belongs to, and so a command substitution the VM makes in it.
    pub evaluation: tcl_runtime_api::CommandEvaluation,
    /// `INVOKE_STK1`/`INVOKE_STK4` of a literal command only: how an emulated
    /// release that keeps the commands running bytecode compiled
    /// (`TclVersion::revalidates_running_bytecode`) binds the invoked command.
    /// Where it compiled the command into the running unit, a command-table
    /// change after the unit was entered does not reach this invocation.
    pub release_binding: Option<tcl_runtime_api::ReleaseBinding>,
    /// A command's boundary instruction only, under such a release: where the
    /// release compiled every command whose binding this command's
    /// specialised instructions rely on, so that running bytecode keeps them
    /// across a command-table change rather than evaluating the command
    /// afresh.
    pub release_hold: Option<tcl_runtime_api::ReleaseBinding>,
    /// A boundary of one of the commands of a script the release evaluates
    /// directly, as `tclsh` evaluates the script file it is given: the
    /// outermost command running, which C's level-0 evaluation names when it
    /// turns an unexpected completion code into an error.
    pub script_command: bool,
    /// Under such a release, the script body this compiler inlined that this
    /// instruction runs part of: `0` for none, otherwise one more than the
    /// body's index in the function.
    pub release_body: u32,
    /// The first instruction of [`Self::release_body`]'s body, where running
    /// it evaluates the body afresh.
    pub release_body_entry: Option<ReleaseBodyEntry>,
    /// Literal command-head `PUSH1`/`PUSH4` only: token provenance carried
    /// through argument substitution to its consuming invoke.
    pub entered_command: Option<EnteredCommandSite>,
    /// `BEGIN_CATCH4` only: the label of the range's handler — where the VM
    /// resumes (stack trimmed, caught completion recorded) when an exceptional
    /// completion unwinds into the range. This is the analogue of C Tcl's
    /// `ExceptionRange.catchOffset`, carried out-of-band (like `foreach_vars`)
    /// so the 4-byte operand keeps C's meaning (the range index) and the
    /// disassembly stays byte-stable. `None` marks a *decorative* range — the
    /// codegen emitted the C-faithful shape but relies on the VM's
    /// activation-stack unwinding instead, so `BEGIN_CATCH4` is inert.
    pub catch_target: Option<String>,
    /// `INVOKE_STK1`/`INVOKE_STK4` only: the emulated release compiles the
    /// command this invoke leaves to the command at run time. Carried
    /// out-of-band so the disassembly stays byte-stable.
    pub release_compiled: Option<ReleaseCompiled>,
}

/// Where a script body this compiler inlined starts, under a release that
/// keeps the commands running bytecode compiled: a body whose owner the
/// release does not compile into the unit enclosing it runs as a unit of its
/// own, compiled afresh each time the owner evaluates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReleaseBodyEntry {
    /// The body enclosing this one ([`Instruction::release_body`]).
    pub parent: u32,
    /// How the release binds the command that owns the body; `Invoked` for a
    /// command it evaluates directly.
    pub owner: tcl_runtime_api::ReleaseBinding,
}

/// A command the emulated release's compiler compiles with its words, which
/// the VM runs as the command does where it reads them as that compiled
/// command would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReleaseCompiled {
    /// The word, counting the command word, that the release compiles as a
    /// script with the command whatever it holds (C's `TclCompileCmdWord`,
    /// whose `INST_EVAL_STK` compiles the value): the VM compiles that value
    /// in place before it invokes, so a canonical list there is no longer
    /// one.
    pub script_word: Option<u8>,
    /// The words, one bit per index counting the command word, that must name
    /// compiled locals of the procedure frame the command runs in. A script
    /// the release compiles outside a procedure body creates no locals and
    /// reaches only that frame's (`TclFindCompiledLocal` without a
    /// `procPtr`), so it compiles the command only where every one is.
    pub frame_local_words: u8,
    /// Whether the release compiles the command only in a procedure body, so
    /// a script compiled apart from one compiles it only where it runs as the
    /// body of a command the release compiled into a procedure body.
    pub in_procedure_only: bool,
}

impl Instruction {
    /// Create a new instruction with default metadata.
    #[must_use]
    pub fn new(op: Op, operands: Vec<Operand>) -> Self {
        Self {
            op,
            operands,
            comment: String::new(),
            offset: -1,
            jump_table: None,
            command_end: None,
            source_line: 0,
            source_cmd_text: String::new(),
            nested_script_line: 0,
            expression_line: 0,
            error_stack_context: None,
            error_info_command: None,
            error_origin: ErrorOrigin::Execution,
            source_command_namespace: String::new(),
            source_command_boundary: SourceCommandBoundary::None,
            completion_option_scope: None,
            source_span: None,
            foreach_vars: None,
            foreach_collect: false,
            foreach_lists: Vec::new(),
            dict_vars: None,
            literal_rep: LiteralRep::Word,
            evaluation: tcl_runtime_api::CommandEvaluation::Compiled,
            release_binding: None,
            release_hold: None,
            script_command: false,
            release_body: 0,
            release_body_entry: None,
            entered_command: None,
            catch_target: None,
            release_compiled: None,
        }
    }
}

/// How the VM pushes a literal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LiteralRep {
    /// A word the VM substitutes as it pushes it (see
    /// `tcl-vm::subst::subst_word`).
    #[default]
    Word,
    /// Its string exactly as it is, with no word substitution: a braced or
    /// constant word, or a value the compiler finished. The analogue of the
    /// reference VM's brace/`_RAW_PREFIX` `PUSH` handling.
    Verbatim,
    /// A list the compiler built from literal words, spelt canonically: C's
    /// `TclCompileListCmd` pushes such a list as its list object, a canonical
    /// list.
    List,
    /// Source escapes for a value containing isolated surrogates. The literal
    /// table stores Rust strings, so the VM decodes these to Tcl UTF on push.
    BackslashWord,
    /// The integer a constant expression folded to, which C pushes as the
    /// integer object its folding computed.
    Integer,
}

/// A statically literal command entered before its remaining words perform
/// substitutions. The VM validates and resolves `binding` at the command-head
/// push and carries the entry through `end`, which labels the instruction
/// immediately after the consuming invoke. Generic invokes dispatch that
/// retained token; specialised `INVOKE_REPLACE` uses it only to guard the
/// outer substitution range, then resolves the rewritten implementation word
/// at the invoke itself.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnteredCommandSite {
    pub binding: tcl_runtime_api::CommandBindingIdentity,
    pub end: String,
}

// Interning tables

/// Intern pool mapping literal strings to object-array indices.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct LiteralTable {
    entries: Vec<String>,
    index: HashMap<String, usize>,
}

impl LiteralTable {
    /// Create a new empty literal table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Get or create a deduplicated index for `value`.
    pub fn intern(&mut self, value: &str) -> usize {
        if let Some(&idx) = self.index.get(value) {
            return idx;
        }
        let idx = self.entries.len();
        self.entries.push(value.to_owned());
        self.index.insert(value.to_owned(), idx);
        idx
    }

    /// Always append `value` (no deduplication).
    pub fn register(&mut self, value: &str) -> usize {
        let idx = self.entries.len();
        self.entries.push(value.to_owned());
        idx
    }

    /// Return all interned entries in order.
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Maps variable names to local variable table (LVT) slot indices.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalVarTable {
    slots: Vec<String>,
    index: HashMap<String, usize>,
    /// Slots the *compiler* allocated for its own bookkeeping — a `dict for`
    /// iterator, a `catch` result temporary — rather than for a variable the
    /// source names.
    ///
    /// They share the table with source locals but are not the source's, and
    /// a consumer asking "does this body name that variable?" must not be
    /// fooled by one. The generated names carry a `#` prefix to avoid
    /// colliding in practice, but that prefix is legal in a Tcl variable name,
    /// so the marker is recorded rather than inferred.
    synthetic: std::collections::HashSet<usize>,
}

impl LocalVarTable {
    /// Create a new LVT, optionally pre-populating with procedure parameters.
    #[must_use]
    pub fn new(params: &[&str]) -> Self {
        let mut lvt = Self::default();
        for &p in params {
            lvt.intern(p);
        }
        lvt
    }

    /// Get or create a slot index the compiler allocated for itself.
    ///
    /// See [`LocalVarTable::synthetic`]; [`Self::is_source_local`] is how a
    /// consumer tells the two apart.
    pub fn intern_synthetic(&mut self, name: &str) -> usize {
        let slot = self.intern(name);
        self.synthetic.insert(slot);
        slot
    }

    /// Allocate each compiler slot again behind all the others, in order, the
    /// old one left unused. Returns each old slot and its new one.
    pub fn renew_synthetic(&mut self) -> Vec<(usize, usize)> {
        let mut old: Vec<usize> = self.synthetic.iter().copied().collect();
        old.sort_unstable();
        old.into_iter()
            .map(|slot| {
                let name = std::mem::take(&mut self.slots[slot]);
                self.index.remove(&name);
                self.slots[slot] = format!("{name}#");
                (slot, self.intern_synthetic(&name))
            })
            .collect()
    }

    /// Whether the compiled source names a local called `name`.
    ///
    /// False both for a name with no slot at all and for one whose only slot
    /// is a compiler temporary.
    #[must_use]
    pub fn is_source_local(&self, name: &str) -> bool {
        self.index
            .get(name)
            .is_some_and(|slot| !self.synthetic.contains(slot))
    }

    /// Whether `name` is a local of the compiler's own, which no script sees.
    #[must_use]
    pub fn is_synthetic(&self, name: &str) -> bool {
        self.index
            .get(name)
            .is_some_and(|slot| self.synthetic.contains(slot))
    }

    /// Get or create a slot index for `name`.
    pub fn intern(&mut self, name: &str) -> usize {
        if let Some(&idx) = self.index.get(name) {
            return idx;
        }
        let idx = self.slots.len();
        self.slots.push(name.to_owned());
        self.index.insert(name.to_owned(), idx);
        idx
    }

    /// Return all variable names in slot order.
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.slots
    }

    /// Number of slots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether the table is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// Complete assembly for one CFG function.
///
/// `Default` yields an empty function (no instructions) — used as the placeholder
/// asm for a scanner-driven activation like the VM's `subst` frame, which never
/// executes bytecode.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FunctionAsm {
    /// Function name.
    pub name: String,
    /// Literal constant pool.
    pub literals: LiteralTable,
    /// Local variable table.
    pub lvt: LocalVarTable,
    /// Instruction stream.
    pub instructions: Vec<Instruction>,
    /// Label → byte offset (populated by the layout pass).
    pub labels: HashMap<String, usize>,
    /// For each instruction inside an inline loop body (by index), the loop's
    /// `(break, continue)` jump targets as **byte offsets**. Lets the executor
    /// catch a `break`/`continue` *returned by a command* (`if {…} $z`, `eval
    /// break`) — which the inline `JUMP` only covers for a *literal*
    /// `break`/`continue` — and jump to the loop's exit/continue point, as C
    /// Tcl's exception ranges do. Either target may be `None` (a `for`-step's
    /// `continue` propagates). Sparse: only loop-body instructions appear.
    pub loop_targets: HashMap<usize, (Option<i32>, Option<i32>)>,
    /// For a procedure body, the 1-based source line of its `proc` definition
    /// (the body's line 1). `errorInfo`'s `(procedure "name" line N)` reports
    /// `N = instruction_line − body_base_line + 1`, so the line is relative to
    /// the proc, not the whole module. `0` for the top level / hand-built asm.
    pub body_base_line: u32,
    /// For an entry in [`ModuleAsm::procedures`], the `proc` command's body
    /// **word value** — the source text with the one substitution braces permit
    /// applied, so it compares equal to the value a runtime `proc` is handed.
    /// `None` for every other function (both top-level shapes, hand-built
    /// assembly, a synthetic proc with no source).
    ///
    /// A runtime consumer keyed by *name* cannot assume the body it is handed
    /// is the body that was compiled: a name is reachable from more than one
    /// `proc` command (a redefinition, opposite arms of an `if`, a second
    /// `eval` after a `rename`), and a compiled unit records only the first.
    /// Comparing this against the body word actually supplied turns that
    /// ambiguity into a cache miss instead of a wrong body.
    ///
    /// A body the script *builds* (`proc p {} "return $x"`) never matches — the
    /// compiler records the unsubstituted word — so it misses and recompiles.
    pub proc_body_src: Option<String>,
    /// Inline command-body regions (`eval {…}` / `while`/`for`/`foreach` bodies)
    /// folded into this function's instruction stream. As an error unwinds past
    /// a covering region the executor synthesises the body frame the *uncompiled*
    /// command would add to `errorInfo` (`("eval" body line N)` + `invoked from
    /// within "eval {…}"`), so an inlined body matches C's `CmdFrame` trace
    /// without de-inlining. Empty when the function holds no inlined bodies.
    pub error_regions: Vec<ErrorRegion>,
    /// Whether this function was compiled with every command invocation kept
    /// on the ordinary runtime-dispatch path. This explicit stamp lets a
    /// runtime distinguish a deliberately de-optimised function from an
    /// optimised function that merely happens to have no binding requirements.
    pub plain_command_dispatch: bool,
    /// Runtime command bindings whose registry implementations this function's
    /// specialised operations assume. Empty for plain-dispatch bytecode.
    pub command_bindings: Vec<tcl_runtime_api::CommandBindingIdentity>,
    /// Exact user-procedure bindings whose bodies were copied into this
    /// function by an executable inlining transform.
    pub procedure_bindings: Vec<tcl_runtime_api::ProcedureBindingIdentity>,
    /// The spec-pack facts this function's specialised sites rest on
    /// ([`tcl_runtime_api::SiteClaim`]): admission requires every claim's
    /// stamp among the pack facts the VM holds. Empty for a function no pack
    /// fact reached, which admits on its bindings alone.
    pub site_claims: Vec<tcl_runtime_api::SiteClaim>,
    /// The operand widths the instructions were laid out in: what each one's
    /// size and name are, and so every byte offset.
    pub encoding: OperandEncoding,
}

impl FunctionAsm {
    /// An instruction line of this function counted from its body's first
    /// line, as an error reports it.
    #[must_use]
    pub const fn body_line(&self, line: u32) -> u32 {
        if self.body_base_line == 0 || line == 0 {
            line
        } else {
            line.saturating_sub(self.body_base_line).saturating_add(1)
        }
    }

    /// The command `errorInfo` names for `instruction`, its line, and the
    /// commands logged after it ([`Instruction::error_info_enclosing`]), the
    /// lines counted as [`Self::body_line`] does.
    #[must_use]
    pub fn error_info(&self, instruction: &Instruction) -> (String, u32, Vec<(String, u32)>) {
        let (text, line) = instruction.error_info_text();
        let enclosing = instruction
            .error_info_enclosing()
            .iter()
            .map(|(text, line)| (text.clone(), self.body_line(*line)))
            .collect();
        (text.to_owned(), self.body_line(line), enclosing)
    }

    /// The rungs this function's sites rest on, read off what it records.
    ///
    /// Generic dispatch, rung 0, is always among them: every function's words
    /// were decoded under the release it was compiled for. A pack-fact claim
    /// is rung 1, a builtin-alias claim rung 2, a reference-body claim or an
    /// inlined procedure body rung 3, and a specialisation resting on a
    /// shipped implementation's identity — every command binding — rung 4.
    #[must_use]
    pub fn rungs(&self) -> tcl_runtime_api::RungSet {
        use tcl_runtime_api::{Rung, SiteClaim};

        let mut rungs = tcl_runtime_api::RungSet::of(Rung::Generic);
        for claim in &self.site_claims {
            rungs = rungs.with(match claim {
                SiteClaim::PackFacts(_) => Rung::PackFacts,
                SiteClaim::BuiltinAlias { .. } => Rung::BuiltinAlias,
                SiteClaim::ReferenceBody { .. } => Rung::ReferenceBody,
            });
        }
        if !self.procedure_bindings.is_empty() {
            rungs = rungs.with(Rung::ReferenceBody);
        }
        if !self.command_bindings.is_empty() {
            rungs = rungs.with(Rung::ShippedBacking);
        }
        rungs
    }
}

/// An inlined command body's instruction range and the `errorInfo` frame the
/// enclosing command (`eval`, a loop, `if`, `switch`) would add when its body
/// errors — the compiled analogue of C's per-command `CmdFrame`. Populated by
/// codegen when it folds a literal body inline (so the LSP keeps its inlined
/// view), consumed by the executor as an error unwinds (see
/// `FunctionAsm::error_regions`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ErrorRegion {
    /// Start byte offset of the enclosing command's source span (inclusive). An
    /// instruction is covered when its `source_span` lies within `[start, end)`,
    /// so coverage is matched by source containment — robust to instruction
    /// reordering and exact across interleaved (non-body) instructions.
    pub start: u32,
    /// End byte offset of the enclosing command's source span (exclusive).
    pub end: u32,
    /// The frame the body adds before the command is logged.
    pub frame: ErrorRegionFrame,
    /// The enclosing command's surface text, for its `invoked from within "…"`
    /// frame (truncated to 150 bytes by the logger, as in C).
    pub cmd_text: String,
    /// One less than the body's first source line: a covered instruction's
    /// body-relative line is `instruction_line − line_base` (so the body frame
    /// reports a line relative to the body, not the whole module).
    pub line_base: u32,
    /// The enclosing command's own source line — the line its `invoked from
    /// within` frame contributes to any further-out (proc) frame.
    pub cmd_line: u32,
    /// Whether the release compiles the command in a procedure body, so the
    /// region adds no frame where its script runs as part of one.
    pub compiled_in_procedure: bool,
}

/// The `errorInfo` frame an [`ErrorRegion`] adds, `N` the failing command's
/// line within the body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ErrorRegionFrame {
    /// `("LABEL" body line N)`: `eval`, `foreach`, `while`, `for`, `lmap`.
    Body(String),
    /// `(TEXT line N)`: a `switch` arm's `"PATTERN" arm`.
    Line(String),
    /// `(TEXT)`: `"for" initial command`.
    Fixed(String),
    /// None: the command is logged alone (`if`).
    None,
}

/// Assembly for an entire module.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModuleAsm {
    /// Exact interned dialect profile selected during lowering/codegen.  A VM
    /// must reject an AOT module compiled for another profile rather than
    /// treating its specialised opcodes as belonging to its current surface.
    #[serde(with = "cache::profile")]
    pub profile: &'static tcl_dialect::DialectProfile,
    /// Original module source, retained so a reusable optimised artifact can
    /// be recompiled through the plain-dispatch capability after invalidation.
    pub source: String,
    /// Canonical unrooted constructed namespace in which the top-level
    /// assembly was specialised.  This is part of the artifact's executable
    /// provenance: an unqualified command may resolve to a different binding
    /// when the same source is entered from another namespace.
    pub source_namespace: String,
    /// Whether lowering suppressed every registry-driven specialised command
    /// path. Runtimes validate this explicit capability stamp instead of
    /// inferring plain dispatch from an accidentally-empty dependency list.
    pub plain_command_dispatch: bool,
    /// Top-level script assembly — the unit entered as a *script*.
    pub top_level: FunctionAsm,
    /// The same top level emitted as a **procedure body**: LVT variable forms
    /// (`STORE_SCALAR1`, `INCR_SCALAR1`, `LAPPEND_SCALAR1`, the compiled
    /// `unset`) and the proc return protocol, exactly as an entry in
    /// [`Self::procedures`] is emitted.
    ///
    /// A body compiled at run time — `proc`'s body when the pre-compiled entry
    /// misses, an `apply` lambda, a `TclOO` method — is the *whole* source the
    /// compiler was handed, so it arrives here as a top level rather than as a
    /// procedure. Running that as a script would deny every dynamically
    /// compiled body the `is_proc` specialisation an AOT-compiled one gets, and
    /// the two would diverge on any semantics the specialised opcodes carry
    /// (C's `INST_LAPPEND_SCALAR` omits `TCL_TRACE_READS`; `INST_UNSET_ARRAY`
    /// reports a two-part access). Both shapes are emitted so the consumer
    /// picks by how it will *enter* the code, not by how it was compiled.
    ///
    /// The local variable table is not pre-seeded with parameter names (the
    /// compiler is handed a body, never its parameter list), so slot *order*
    /// can differ from the AOT form. Slots resolve by name at run time, so this
    /// is a disassembly difference only.
    pub top_level_body: FunctionAsm,
    /// Procedure assemblies keyed by canonical rooted constructed name.
    /// These keys are identities, not written Tcl names; consumers remove the
    /// root marker exactly once and never re-canonicalise the remainder.
    pub procedures: HashMap<String, FunctionAsm>,
    /// Source identity for each statically emitted procedure body. Runtimes
    /// use this to admit a fast precompiled body only for the exact `proc`
    /// definition that produced it, never by command name alone.
    pub procedure_provenance: HashMap<String, ProcedureProvenance>,
    /// What this artefact says about the world it was compiled for: the
    /// environment, release and build of [`Self::profile`], the package
    /// floors, the pack facts any function's sites rest on, and the ABI,
    /// intrinsic table and embedded library it assumed. A VM refuses the
    /// rungs a disagreeing field rests on. Shared, because every unit made
    /// from the module keeps it. `None` for assembly no compiler produced,
    /// which is admitted on its profile and bindings alone.
    #[serde(with = "cache::manifest")]
    pub manifest: Option<std::sync::Arc<tcl_runtime_api::ArtefactIdentityManifest>>,
}

impl ModuleAsm {
    /// The pack facts any function of this module rests on: every site
    /// claim's stamp, sorted and without repeats.
    #[must_use]
    pub fn claimed_packs(&self) -> Vec<tcl_runtime_api::PackFactStamp> {
        let mut packs: Vec<tcl_runtime_api::PackFactStamp> =
            [&self.top_level, &self.top_level_body]
                .into_iter()
                .chain(self.procedures.values())
                .flat_map(|function| function.site_claims.iter())
                .map(|claim| claim.facts().clone())
                .collect();
        packs.sort();
        packs.dedup();
        packs
    }
}

/// Exact source provenance for a compiler-emitted procedure body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProcedureProvenance {
    /// Canonical rooted constructed procedure key. This is not a written Tcl
    /// name: consumers remove exactly the leading root marker and must never
    /// feed the remainder back through written-name canonicalisation (a `:`
    /// namespace segment would become ambiguous).
    pub name: String,
    /// Raw formal-parameter list value, including defaults.
    pub parameters: String,
    /// Raw procedure body value.
    pub body: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_relative_imm_stays_in_the_band() {
        assert_eq!(end_relative_imm(0), Some(INDEX_END));
        assert_eq!(end_relative_imm(-1), Some(INDEX_END - 1));
        assert_eq!(end_relative_imm(2), Some(INDEX_END + 2));
        assert_eq!(
            end_relative_imm(1 - i64::from(INDEX_END_BAND)),
            Some(INDEX_END - INDEX_END_BAND + 1)
        );
        assert_eq!(end_relative_imm(-i64::from(INDEX_END_BAND)), None);
        assert_eq!(end_relative_imm(-2_147_483_648), None);
        assert_eq!(end_relative_imm(-2_147_483_649), None);
    }

    #[test]
    fn str_class_roundtrip() {
        for name in [
            "alnum", "alpha", "ascii", "control", "digit", "graph", "lower", "print", "punct",
            "space", "upper", "wordchar", "xdigit",
        ] {
            let id = str_class_id(name).unwrap();
            assert_eq!(str_class_name(id), Some(name));
        }
    }

    #[test]
    fn op_mnemonic() {
        assert_eq!(Op::PUSH1.mnemonic(), "push1");
        assert_eq!(Op::ADD.mnemonic(), "add");
        assert_eq!(Op::IRULE_CONTAINS.mnemonic(), "iruleContains");
    }

    #[test]
    fn op_family_routing_and_size() {
        // Spot-check one opcode from each `mnemonic_*` family so every routing
        // branch (core / arith / string / list_var / coro_oo / dict_misc) is
        // exercised and none reaches the `unreachable!` fallback; plus one
        // representative per size class for `size`/`is_one_byte`.
        assert_eq!(Op::PUSH1.mnemonic(), "push1");
        assert_eq!(Op::ADD.mnemonic(), "add");
        assert_eq!(Op::STR_EQ.mnemonic(), "streq");
        assert_eq!(Op::LIST.mnemonic(), "list");
        assert_eq!(Op::YIELD.mnemonic(), "yield");
        assert_eq!(Op::DICT_GET.mnemonic(), "dictGet");
        // size classes
        assert!(Op::ADD.is_one_byte());
        assert_eq!(Op::ADD.size(), 1);
        assert_eq!(Op::PUSH1.size(), 2);
        assert_eq!(Op::INCR_SCALAR1_IMM.size(), 3);
        assert_eq!(Op::PUSH4.size(), 5);
        assert_eq!(Op::INVOKE_REPLACE.size(), 6);
        assert_eq!(Op::RETURN_IMM.size(), 9);
        assert!(!Op::PUSH4.is_one_byte());
    }

    #[test]
    fn op_display() {
        assert_eq!(format!("{}", Op::JUMP4), "jump4");
    }

    /// The variable/array/dict/introspection opcodes the VM implements without
    /// codegen support yet: mnemonic and encoded size must match
    /// `tclInstructionTable` (`tclCompile.c`) exactly, since the disassembler
    /// and the byte layout are both derived from them.
    #[test]
    fn op_table_matches_c_instruction_table() {
        for (op, mnemonic, size) in [
            (Op::LOAD_SCALAR_STK, "loadScalarStk", 1),
            (Op::STORE_SCALAR_STK, "storeScalarStk", 1),
            (Op::LOAD_ARRAY4, "loadArray4", 5),
            (Op::STORE_ARRAY4, "storeArray4", 5),
            (Op::INCR_SCALAR_STK, "incrScalarStk", 1),
            (Op::INCR_SCALAR_STK_IMM, "incrScalarStkImm", 2),
            (Op::INCR_ARRAY1, "incrArray1", 2),
            (Op::INCR_ARRAY1_IMM, "incrArray1Imm", 3),
            (Op::INCR_ARRAY_STK, "incrArrayStk", 1),
            (Op::APPEND_ARRAY_STK, "appendArrayStk", 1),
            (Op::LAPPEND_ARRAY_STK, "lappendArrayStk", 1),
            (Op::EXIST_ARRAY, "existArray", 5),
            (Op::EXIST_ARRAY_STK, "existArrayStk", 1),
            (Op::UNSET_ARRAY_STK, "unsetArrayStk", 2),
            (Op::ARRAY_EXISTS_STK, "arrayExistsStk", 1),
            (Op::ARRAY_MAKE_IMM, "arrayMakeImm", 5),
            (Op::ARRAY_MAKE_STK, "arrayMakeStk", 1),
            (Op::VARIABLE, "variable", 5),
            (Op::CONST_IMM, "constImm", 5),
            (Op::CONST_STK, "constStk", 1),
            (Op::CURRENT_NAMESPACE, "currentNamespace", 1),
            (Op::INFO_LEVEL_NUM, "infoLevelNumber", 1),
            (Op::INFO_LEVEL_ARGS, "infoLevelArgs", 1),
            (Op::RESOLVE_CMD, "resolveCmd", 1),
            (Op::ORIGIN_CMD, "originCmd", 1),
            (Op::CLOCK_READ, "clockRead", 2),
            (Op::DICT_GET_DEF, "dictGetDef", 5),
            (Op::DICT_RECOMBINE_STK, "dictRecombineStk", 1),
            (Op::EXPAND_DROP, "expandDrop", 1),
            (Op::YIELD, "yield", 1),
            (Op::YIELD_TO_INVOKE, "yieldToInvoke", 1),
            (Op::CORO_NAME, "coroName", 1),
            (Op::TCLOO_SELF, "tclooSelf", 1),
            (Op::TCLOO_CLASS, "tclooClass", 1),
            (Op::TCLOO_NS, "tclooNamespace", 1),
            (Op::TCLOO_IS_OBJECT, "tclooIsObject", 1),
            (Op::TCLOO_NEXT, "tclooNext", 2),
            (Op::TCLOO_NEXT_CLASS, "tclooNextClass", 2),
        ] {
            assert_eq!(op.mnemonic(), mnemonic, "mnemonic of {op:?}");
            assert_eq!(op.size(), size, "size of {op:?}");
            assert_eq!(
                op.is_one_byte(),
                size == 1,
                "is_one_byte must agree with size for {op:?}"
            );
        }
    }

    /// Every opcode whose *first* operand is an LVT slot must say so, or the
    /// disassembler renders the slot as a bare integer instead of `%vN`.
    #[test]
    fn op_is_lvt_covers_the_new_slot_operands() {
        for op in [
            Op::LOAD_ARRAY4,
            Op::STORE_ARRAY4,
            Op::INCR_ARRAY1,
            Op::INCR_ARRAY1_IMM,
            Op::EXIST_ARRAY,
            Op::ARRAY_MAKE_IMM,
            Op::VARIABLE,
            Op::CONST_IMM,
            Op::LAPPEND_LIST_ARRAY,
            // `OPERAND_LVT4` first in C's instruction table.
            Op::DICT_FIRST,
            Op::DICT_NEXT,
            Op::DICT_UPDATE_START,
            Op::DICT_UPDATE_END,
            Op::DICT_RECOMBINE_IMM,
        ] {
            assert!(op.is_lvt_op(), "{op:?} takes an LVT slot as operand 0");
        }
        // The stack forms name their variable at run time — no slot operand.
        for op in [
            Op::LOAD_SCALAR_STK,
            Op::STORE_SCALAR_STK,
            Op::INCR_ARRAY_STK,
            Op::UNSET_ARRAY_STK,
            Op::ARRAY_MAKE_STK,
            Op::CONST_STK,
            Op::CLOCK_READ,
            Op::DICT_GET_DEF,
            // The coroutine/`TclOO` ops name nothing in the LVT: the
            // `tclooNext`/`tclooNextClass` operand is a stack word count.
            Op::TCLOO_NEXT,
            Op::TCLOO_NEXT_CLASS,
            Op::YIELD,
            Op::CORO_NAME,
            Op::TCLOO_SELF,
        ] {
            assert!(!op.is_lvt_op(), "{op:?} has no LVT operand");
        }
    }

    #[test]
    fn op_is_lvt() {
        assert!(Op::LOAD_SCALAR1.is_lvt_op());
        assert!(!Op::ADD.is_lvt_op());
    }

    #[test]
    fn op_is_jump() {
        assert!(Op::JUMP1.is_jump());
        assert!(Op::JUMP_FALSE4.is_jump());
        assert!(!Op::ADD.is_jump());
    }

    #[test]
    fn op_from_binop() {
        assert_eq!(Op::from_binop(BinOp::Add), Some(Op::ADD));
        assert_eq!(Op::from_binop(BinOp::Contains), Some(Op::IRULE_CONTAINS));
    }

    /// The exhaustive routing gate the family helpers' doc comments promise:
    /// every `Op` variant reaches exactly one `mnemonic_*` family and one
    /// size class without hitting the `unreachable!` fallbacks. The `match`
    /// below lists every variant, so adding an opcode without extending it —
    /// and therefore without deciding its family and size — fails to compile
    /// here first.
    #[test]
    #[allow(clippy::too_many_lines)] // one arm per Op variant — the length IS the exhaustiveness gate
    fn opcode_family_partition_total() {
        #[allow(clippy::too_many_lines)] // ditto: the match must list every variant
        fn touch(op: Op) -> (&'static str, u8) {
            match op {
                Op::PUSH1 => (Op::PUSH1.mnemonic(), Op::PUSH1.size()),
                Op::PUSH4 => (Op::PUSH4.mnemonic(), Op::PUSH4.size()),
                Op::POP => (Op::POP.mnemonic(), Op::POP.size()),
                Op::DUP => (Op::DUP.mnemonic(), Op::DUP.size()),
                Op::LOAD_SCALAR1 => (Op::LOAD_SCALAR1.mnemonic(), Op::LOAD_SCALAR1.size()),
                Op::LOAD_SCALAR4 => (Op::LOAD_SCALAR4.mnemonic(), Op::LOAD_SCALAR4.size()),
                Op::STORE_SCALAR1 => (Op::STORE_SCALAR1.mnemonic(), Op::STORE_SCALAR1.size()),
                Op::STORE_SCALAR4 => (Op::STORE_SCALAR4.mnemonic(), Op::STORE_SCALAR4.size()),
                Op::INCR_SCALAR1 => (Op::INCR_SCALAR1.mnemonic(), Op::INCR_SCALAR1.size()),
                Op::INCR_SCALAR1_IMM => {
                    (Op::INCR_SCALAR1_IMM.mnemonic(), Op::INCR_SCALAR1_IMM.size())
                }
                Op::INVOKE_STK1 => (Op::INVOKE_STK1.mnemonic(), Op::INVOKE_STK1.size()),
                Op::INVOKE_STK4 => (Op::INVOKE_STK4.mnemonic(), Op::INVOKE_STK4.size()),
                Op::EVAL_STK => (Op::EVAL_STK.mnemonic(), Op::EVAL_STK.size()),
                Op::EXPR_STK => (Op::EXPR_STK.mnemonic(), Op::EXPR_STK.size()),
                Op::JUMP1 => (Op::JUMP1.mnemonic(), Op::JUMP1.size()),
                Op::JUMP4 => (Op::JUMP4.mnemonic(), Op::JUMP4.size()),
                Op::JUMP_TRUE1 => (Op::JUMP_TRUE1.mnemonic(), Op::JUMP_TRUE1.size()),
                Op::JUMP_TRUE4 => (Op::JUMP_TRUE4.mnemonic(), Op::JUMP_TRUE4.size()),
                Op::JUMP_FALSE1 => (Op::JUMP_FALSE1.mnemonic(), Op::JUMP_FALSE1.size()),
                Op::JUMP_FALSE4 => (Op::JUMP_FALSE4.mnemonic(), Op::JUMP_FALSE4.size()),
                Op::ADD => (Op::ADD.mnemonic(), Op::ADD.size()),
                Op::SUB => (Op::SUB.mnemonic(), Op::SUB.size()),
                Op::MULT => (Op::MULT.mnemonic(), Op::MULT.size()),
                Op::DIV => (Op::DIV.mnemonic(), Op::DIV.size()),
                Op::MOD => (Op::MOD.mnemonic(), Op::MOD.size()),
                Op::EXPON => (Op::EXPON.mnemonic(), Op::EXPON.size()),
                Op::LSHIFT => (Op::LSHIFT.mnemonic(), Op::LSHIFT.size()),
                Op::RSHIFT => (Op::RSHIFT.mnemonic(), Op::RSHIFT.size()),
                Op::BITOR => (Op::BITOR.mnemonic(), Op::BITOR.size()),
                Op::BITXOR => (Op::BITXOR.mnemonic(), Op::BITXOR.size()),
                Op::BITAND => (Op::BITAND.mnemonic(), Op::BITAND.size()),
                Op::EQ => (Op::EQ.mnemonic(), Op::EQ.size()),
                Op::NEQ => (Op::NEQ.mnemonic(), Op::NEQ.size()),
                Op::LT => (Op::LT.mnemonic(), Op::LT.size()),
                Op::GT => (Op::GT.mnemonic(), Op::GT.size()),
                Op::LE => (Op::LE.mnemonic(), Op::LE.size()),
                Op::GE => (Op::GE.mnemonic(), Op::GE.size()),
                Op::STR_EQ => (Op::STR_EQ.mnemonic(), Op::STR_EQ.size()),
                Op::STR_NEQ => (Op::STR_NEQ.mnemonic(), Op::STR_NEQ.size()),
                Op::STR_CMP => (Op::STR_CMP.mnemonic(), Op::STR_CMP.size()),
                Op::STR_LT => (Op::STR_LT.mnemonic(), Op::STR_LT.size()),
                Op::STR_GT => (Op::STR_GT.mnemonic(), Op::STR_GT.size()),
                Op::STR_LE => (Op::STR_LE.mnemonic(), Op::STR_LE.size()),
                Op::STR_GE => (Op::STR_GE.mnemonic(), Op::STR_GE.size()),
                Op::STR_CONCAT1 => (Op::STR_CONCAT1.mnemonic(), Op::STR_CONCAT1.size()),
                Op::STR_LEN => (Op::STR_LEN.mnemonic(), Op::STR_LEN.size()),
                Op::STR_INDEX => (Op::STR_INDEX.mnemonic(), Op::STR_INDEX.size()),
                Op::LIST => (Op::LIST.mnemonic(), Op::LIST.size()),
                Op::LIST_LENGTH => (Op::LIST_LENGTH.mnemonic(), Op::LIST_LENGTH.size()),
                Op::LIST_INDEX => (Op::LIST_INDEX.mnemonic(), Op::LIST_INDEX.size()),
                Op::LIST_INDEX_IMM => (Op::LIST_INDEX_IMM.mnemonic(), Op::LIST_INDEX_IMM.size()),
                Op::LIST_RANGE_IMM => (Op::LIST_RANGE_IMM.mnemonic(), Op::LIST_RANGE_IMM.size()),
                Op::LINDEX_MULTI => (Op::LINDEX_MULTI.mnemonic(), Op::LINDEX_MULTI.size()),
                Op::APPEND_SCALAR1 => (Op::APPEND_SCALAR1.mnemonic(), Op::APPEND_SCALAR1.size()),
                Op::APPEND_SCALAR4 => (Op::APPEND_SCALAR4.mnemonic(), Op::APPEND_SCALAR4.size()),
                Op::LAPPEND_SCALAR1 => (Op::LAPPEND_SCALAR1.mnemonic(), Op::LAPPEND_SCALAR1.size()),
                Op::LAPPEND_SCALAR4 => (Op::LAPPEND_SCALAR4.mnemonic(), Op::LAPPEND_SCALAR4.size()),
                Op::APPEND_ARRAY1 => (Op::APPEND_ARRAY1.mnemonic(), Op::APPEND_ARRAY1.size()),
                Op::APPEND_ARRAY4 => (Op::APPEND_ARRAY4.mnemonic(), Op::APPEND_ARRAY4.size()),
                Op::LAPPEND_ARRAY1 => (Op::LAPPEND_ARRAY1.mnemonic(), Op::LAPPEND_ARRAY1.size()),
                Op::LAPPEND_ARRAY4 => (Op::LAPPEND_ARRAY4.mnemonic(), Op::LAPPEND_ARRAY4.size()),
                Op::RETURN_IMM => (Op::RETURN_IMM.mnemonic(), Op::RETURN_IMM.size()),
                Op::DONE => (Op::DONE.mnemonic(), Op::DONE.size()),
                Op::START_CMD => (Op::START_CMD.mnemonic(), Op::START_CMD.size()),
                Op::BREAK => (Op::BREAK.mnemonic(), Op::BREAK.size()),
                Op::CONTINUE => (Op::CONTINUE.mnemonic(), Op::CONTINUE.size()),
                Op::BEGIN_CATCH4 => (Op::BEGIN_CATCH4.mnemonic(), Op::BEGIN_CATCH4.size()),
                Op::END_CATCH => (Op::END_CATCH.mnemonic(), Op::END_CATCH.size()),
                Op::PUSH_RESULT => (Op::PUSH_RESULT.mnemonic(), Op::PUSH_RESULT.size()),
                Op::PUSH_RETURN_CODE => {
                    (Op::PUSH_RETURN_CODE.mnemonic(), Op::PUSH_RETURN_CODE.size())
                }
                Op::RETURN_CODE_BRANCH => (
                    Op::RETURN_CODE_BRANCH.mnemonic(),
                    Op::RETURN_CODE_BRANCH.size(),
                ),
                Op::FOREACH_START => (Op::FOREACH_START.mnemonic(), Op::FOREACH_START.size()),
                Op::FOREACH_STEP => (Op::FOREACH_STEP.mnemonic(), Op::FOREACH_STEP.size()),
                Op::FOREACH_END => (Op::FOREACH_END.mnemonic(), Op::FOREACH_END.size()),
                Op::FOREACH_START4 => (Op::FOREACH_START4.mnemonic(), Op::FOREACH_START4.size()),
                Op::FOREACH_STEP4 => (Op::FOREACH_STEP4.mnemonic(), Op::FOREACH_STEP4.size()),
                Op::LMAP_COLLECT => (Op::LMAP_COLLECT.mnemonic(), Op::LMAP_COLLECT.size()),
                Op::DICT_FIRST => (Op::DICT_FIRST.mnemonic(), Op::DICT_FIRST.size()),
                Op::DICT_NEXT => (Op::DICT_NEXT.mnemonic(), Op::DICT_NEXT.size()),
                Op::DICT_UPDATE_START => (
                    Op::DICT_UPDATE_START.mnemonic(),
                    Op::DICT_UPDATE_START.size(),
                ),
                Op::DICT_UPDATE_END => (Op::DICT_UPDATE_END.mnemonic(), Op::DICT_UPDATE_END.size()),
                Op::DICT_EXPAND => (Op::DICT_EXPAND.mnemonic(), Op::DICT_EXPAND.size()),
                Op::DICT_RECOMBINE_IMM => (
                    Op::DICT_RECOMBINE_IMM.mnemonic(),
                    Op::DICT_RECOMBINE_IMM.size(),
                ),
                Op::DICT_RECOMBINE_STK => (
                    Op::DICT_RECOMBINE_STK.mnemonic(),
                    Op::DICT_RECOMBINE_STK.size(),
                ),
                Op::DICT_GET_DEF => (Op::DICT_GET_DEF.mnemonic(), Op::DICT_GET_DEF.size()),
                Op::JUMP_TABLE => (Op::JUMP_TABLE.mnemonic(), Op::JUMP_TABLE.size()),
                Op::NOP => (Op::NOP.mnemonic(), Op::NOP.size()),
                Op::UMINUS => (Op::UMINUS.mnemonic(), Op::UMINUS.size()),
                Op::UPLUS => (Op::UPLUS.mnemonic(), Op::UPLUS.size()),
                Op::BITNOT => (Op::BITNOT.mnemonic(), Op::BITNOT.size()),
                Op::LNOT => (Op::LNOT.mnemonic(), Op::LNOT.size()),
                Op::NOT => (Op::NOT.mnemonic(), Op::NOT.size()),
                Op::LAND => (Op::LAND.mnemonic(), Op::LAND.size()),
                Op::LOR => (Op::LOR.mnemonic(), Op::LOR.size()),
                Op::LIST_IN => (Op::LIST_IN.mnemonic(), Op::LIST_IN.size()),
                Op::LIST_NOT_IN => (Op::LIST_NOT_IN.mnemonic(), Op::LIST_NOT_IN.size()),
                Op::STR_MAP => (Op::STR_MAP.mnemonic(), Op::STR_MAP.size()),
                Op::STR_FIND => (Op::STR_FIND.mnemonic(), Op::STR_FIND.size()),
                Op::STR_RFIND => (Op::STR_RFIND.mnemonic(), Op::STR_RFIND.size()),
                Op::STR_REPLACE => (Op::STR_REPLACE.mnemonic(), Op::STR_REPLACE.size()),
                Op::STR_TRIM => (Op::STR_TRIM.mnemonic(), Op::STR_TRIM.size()),
                Op::STR_TRIM_LEFT => (Op::STR_TRIM_LEFT.mnemonic(), Op::STR_TRIM_LEFT.size()),
                Op::STR_TRIM_RIGHT => (Op::STR_TRIM_RIGHT.mnemonic(), Op::STR_TRIM_RIGHT.size()),
                Op::STR_MATCH => (Op::STR_MATCH.mnemonic(), Op::STR_MATCH.size()),
                Op::STR_UPPER => (Op::STR_UPPER.mnemonic(), Op::STR_UPPER.size()),
                Op::STR_LOWER => (Op::STR_LOWER.mnemonic(), Op::STR_LOWER.size()),
                Op::STR_TITLE => (Op::STR_TITLE.mnemonic(), Op::STR_TITLE.size()),
                Op::STR_RANGE => (Op::STR_RANGE.mnemonic(), Op::STR_RANGE.size()),
                Op::STR_RANGE_IMM => (Op::STR_RANGE_IMM.mnemonic(), Op::STR_RANGE_IMM.size()),
                Op::STR_REVERSE => (Op::STR_REVERSE.mnemonic(), Op::STR_REVERSE.size()),
                Op::STR_REPEAT => (Op::STR_REPEAT.mnemonic(), Op::STR_REPEAT.size()),
                Op::REGEXP => (Op::REGEXP.mnemonic(), Op::REGEXP.size()),
                Op::STORE_STK => (Op::STORE_STK.mnemonic(), Op::STORE_STK.size()),
                Op::LOAD_STK => (Op::LOAD_STK.mnemonic(), Op::LOAD_STK.size()),
                Op::STORE_ARRAY_STK => (Op::STORE_ARRAY_STK.mnemonic(), Op::STORE_ARRAY_STK.size()),
                Op::LOAD_ARRAY_STK => (Op::LOAD_ARRAY_STK.mnemonic(), Op::LOAD_ARRAY_STK.size()),
                Op::LOAD_SCALAR_STK => (Op::LOAD_SCALAR_STK.mnemonic(), Op::LOAD_SCALAR_STK.size()),
                Op::STORE_SCALAR_STK => {
                    (Op::STORE_SCALAR_STK.mnemonic(), Op::STORE_SCALAR_STK.size())
                }
                Op::INCR_STK => (Op::INCR_STK.mnemonic(), Op::INCR_STK.size()),
                Op::INCR_STK_IMM => (Op::INCR_STK_IMM.mnemonic(), Op::INCR_STK_IMM.size()),
                Op::INCR_ARRAY_STK_IMM => (
                    Op::INCR_ARRAY_STK_IMM.mnemonic(),
                    Op::INCR_ARRAY_STK_IMM.size(),
                ),
                Op::INCR_SCALAR_STK => (Op::INCR_SCALAR_STK.mnemonic(), Op::INCR_SCALAR_STK.size()),
                Op::INCR_SCALAR_STK_IMM => (
                    Op::INCR_SCALAR_STK_IMM.mnemonic(),
                    Op::INCR_SCALAR_STK_IMM.size(),
                ),
                Op::INCR_ARRAY1 => (Op::INCR_ARRAY1.mnemonic(), Op::INCR_ARRAY1.size()),
                Op::INCR_ARRAY1_IMM => (Op::INCR_ARRAY1_IMM.mnemonic(), Op::INCR_ARRAY1_IMM.size()),
                Op::INCR_ARRAY_STK => (Op::INCR_ARRAY_STK.mnemonic(), Op::INCR_ARRAY_STK.size()),
                Op::APPEND_STK => (Op::APPEND_STK.mnemonic(), Op::APPEND_STK.size()),
                Op::LAPPEND_STK => (Op::LAPPEND_STK.mnemonic(), Op::LAPPEND_STK.size()),
                Op::APPEND_ARRAY_STK => {
                    (Op::APPEND_ARRAY_STK.mnemonic(), Op::APPEND_ARRAY_STK.size())
                }
                Op::LAPPEND_ARRAY_STK => (
                    Op::LAPPEND_ARRAY_STK.mnemonic(),
                    Op::LAPPEND_ARRAY_STK.size(),
                ),
                Op::LAPPEND_LIST => (Op::LAPPEND_LIST.mnemonic(), Op::LAPPEND_LIST.size()),
                Op::LAPPEND_LIST_STK => {
                    (Op::LAPPEND_LIST_STK.mnemonic(), Op::LAPPEND_LIST_STK.size())
                }
                Op::LAPPEND_LIST_ARRAY_STK => (
                    Op::LAPPEND_LIST_ARRAY_STK.mnemonic(),
                    Op::LAPPEND_LIST_ARRAY_STK.size(),
                ),
                Op::STORE_ARRAY1 => (Op::STORE_ARRAY1.mnemonic(), Op::STORE_ARRAY1.size()),
                Op::LOAD_ARRAY1 => (Op::LOAD_ARRAY1.mnemonic(), Op::LOAD_ARRAY1.size()),
                Op::STORE_ARRAY4 => (Op::STORE_ARRAY4.mnemonic(), Op::STORE_ARRAY4.size()),
                Op::LOAD_ARRAY4 => (Op::LOAD_ARRAY4.mnemonic(), Op::LOAD_ARRAY4.size()),
                Op::LAPPEND_LIST_ARRAY => (
                    Op::LAPPEND_LIST_ARRAY.mnemonic(),
                    Op::LAPPEND_LIST_ARRAY.size(),
                ),
                Op::ARRAY_EXISTS_IMM => {
                    (Op::ARRAY_EXISTS_IMM.mnemonic(), Op::ARRAY_EXISTS_IMM.size())
                }
                Op::ARRAY_EXISTS_STK => {
                    (Op::ARRAY_EXISTS_STK.mnemonic(), Op::ARRAY_EXISTS_STK.size())
                }
                Op::ARRAY_MAKE_IMM => (Op::ARRAY_MAKE_IMM.mnemonic(), Op::ARRAY_MAKE_IMM.size()),
                Op::ARRAY_MAKE_STK => (Op::ARRAY_MAKE_STK.mnemonic(), Op::ARRAY_MAKE_STK.size()),
                Op::UNSET_STK => (Op::UNSET_STK.mnemonic(), Op::UNSET_STK.size()),
                Op::UNSET_SCALAR => (Op::UNSET_SCALAR.mnemonic(), Op::UNSET_SCALAR.size()),
                Op::UNSET_ARRAY => (Op::UNSET_ARRAY.mnemonic(), Op::UNSET_ARRAY.size()),
                Op::UNSET_ARRAY_STK => (Op::UNSET_ARRAY_STK.mnemonic(), Op::UNSET_ARRAY_STK.size()),
                Op::EXIST_ARRAY => (Op::EXIST_ARRAY.mnemonic(), Op::EXIST_ARRAY.size()),
                Op::EXIST_ARRAY_STK => (Op::EXIST_ARRAY_STK.mnemonic(), Op::EXIST_ARRAY_STK.size()),
                Op::CONST_IMM => (Op::CONST_IMM.mnemonic(), Op::CONST_IMM.size()),
                Op::CONST_STK => (Op::CONST_STK.mnemonic(), Op::CONST_STK.size()),
                Op::VARIABLE => (Op::VARIABLE.mnemonic(), Op::VARIABLE.size()),
                Op::TAILCALL => (Op::TAILCALL.mnemonic(), Op::TAILCALL.size()),
                Op::CONCAT_STK => (Op::CONCAT_STK.mnemonic(), Op::CONCAT_STK.size()),
                Op::TRY_CVT_TO_NUMERIC => (
                    Op::TRY_CVT_TO_NUMERIC.mnemonic(),
                    Op::TRY_CVT_TO_NUMERIC.size(),
                ),
                Op::VERIFY_DICT => (Op::VERIFY_DICT.mnemonic(), Op::VERIFY_DICT.size()),
                Op::DICT_GET => (Op::DICT_GET.mnemonic(), Op::DICT_GET.size()),
                Op::DICT_EXISTS => (Op::DICT_EXISTS.mnemonic(), Op::DICT_EXISTS.size()),
                Op::INVOKE_REPLACE => (Op::INVOKE_REPLACE.mnemonic(), Op::INVOKE_REPLACE.size()),
                Op::EXIST_STK => (Op::EXIST_STK.mnemonic(), Op::EXIST_STK.size()),
                Op::EXIST_SCALAR => (Op::EXIST_SCALAR.mnemonic(), Op::EXIST_SCALAR.size()),
                Op::DICT_SET => (Op::DICT_SET.mnemonic(), Op::DICT_SET.size()),
                Op::DICT_UNSET => (Op::DICT_UNSET.mnemonic(), Op::DICT_UNSET.size()),
                Op::DICT_INCR_IMM => (Op::DICT_INCR_IMM.mnemonic(), Op::DICT_INCR_IMM.size()),
                Op::DICT_APPEND => (Op::DICT_APPEND.mnemonic(), Op::DICT_APPEND.size()),
                Op::DICT_LAPPEND => (Op::DICT_LAPPEND.mnemonic(), Op::DICT_LAPPEND.size()),
                Op::UPVAR => (Op::UPVAR.mnemonic(), Op::UPVAR.size()),
                Op::NSUPVAR => (Op::NSUPVAR.mnemonic(), Op::NSUPVAR.size()),
                Op::LREPLACE4 => (Op::LREPLACE4.mnemonic(), Op::LREPLACE4.size()),
                Op::OVER => (Op::OVER.mnemonic(), Op::OVER.size()),
                Op::LSET_FLAT => (Op::LSET_FLAT.mnemonic(), Op::LSET_FLAT.size()),
                Op::LSET_LIST => (Op::LSET_LIST.mnemonic(), Op::LSET_LIST.size()),
                Op::LIST_CONCAT => (Op::LIST_CONCAT.mnemonic(), Op::LIST_CONCAT.size()),
                Op::PUSH_RETURN_OPTS => {
                    (Op::PUSH_RETURN_OPTS.mnemonic(), Op::PUSH_RETURN_OPTS.size())
                }
                Op::RETURN_STK => (Op::RETURN_STK.mnemonic(), Op::RETURN_STK.size()),
                Op::REVERSE => (Op::REVERSE.mnemonic(), Op::REVERSE.size()),
                Op::SWAP => (Op::SWAP.mnemonic(), Op::SWAP.size()),
                Op::DICT_PUT => (Op::DICT_PUT.mnemonic(), Op::DICT_PUT.size()),
                Op::ERROR_PREFIX_EQ => (Op::ERROR_PREFIX_EQ.mnemonic(), Op::ERROR_PREFIX_EQ.size()),
                Op::JUMP_TABLE_NUM => (Op::JUMP_TABLE_NUM.mnemonic(), Op::JUMP_TABLE_NUM.size()),
                Op::NUMERIC_TYPE => (Op::NUMERIC_TYPE.mnemonic(), Op::NUMERIC_TYPE.size()),
                Op::TRY_CVT_TO_BOOLEAN => (
                    Op::TRY_CVT_TO_BOOLEAN.mnemonic(),
                    Op::TRY_CVT_TO_BOOLEAN.size(),
                ),
                Op::STR_CLASS => (Op::STR_CLASS.mnemonic(), Op::STR_CLASS.size()),
                Op::SYNTAX => (Op::SYNTAX.mnemonic(), Op::SYNTAX.size()),
                Op::IRULE_CONTAINS => (Op::IRULE_CONTAINS.mnemonic(), Op::IRULE_CONTAINS.size()),
                Op::IRULE_STARTS_WITH => (
                    Op::IRULE_STARTS_WITH.mnemonic(),
                    Op::IRULE_STARTS_WITH.size(),
                ),
                Op::IRULE_ENDS_WITH => (Op::IRULE_ENDS_WITH.mnemonic(), Op::IRULE_ENDS_WITH.size()),
                Op::IRULE_EQUALS => (Op::IRULE_EQUALS.mnemonic(), Op::IRULE_EQUALS.size()),
                Op::IRULE_MATCHES_GLOB => (
                    Op::IRULE_MATCHES_GLOB.mnemonic(),
                    Op::IRULE_MATCHES_GLOB.size(),
                ),
                Op::IRULE_MATCHES_REGEX => (
                    Op::IRULE_MATCHES_REGEX.mnemonic(),
                    Op::IRULE_MATCHES_REGEX.size(),
                ),
                Op::IRULE_MATCHES => (Op::IRULE_MATCHES.mnemonic(), Op::IRULE_MATCHES.size()),
                Op::IRULE_WORD_AND => (Op::IRULE_WORD_AND.mnemonic(), Op::IRULE_WORD_AND.size()),
                Op::IRULE_WORD_OR => (Op::IRULE_WORD_OR.mnemonic(), Op::IRULE_WORD_OR.size()),
                Op::IRULE_WORD_NOT => (Op::IRULE_WORD_NOT.mnemonic(), Op::IRULE_WORD_NOT.size()),
                Op::EXPAND_START => (Op::EXPAND_START.mnemonic(), Op::EXPAND_START.size()),
                Op::EXPAND_STKTOP => (Op::EXPAND_STKTOP.mnemonic(), Op::EXPAND_STKTOP.size()),
                Op::INVOKE_EXPANDED => (Op::INVOKE_EXPANDED.mnemonic(), Op::INVOKE_EXPANDED.size()),
                Op::EXPAND_DROP => (Op::EXPAND_DROP.mnemonic(), Op::EXPAND_DROP.size()),
                Op::CURRENT_NAMESPACE => (
                    Op::CURRENT_NAMESPACE.mnemonic(),
                    Op::CURRENT_NAMESPACE.size(),
                ),
                Op::INFO_LEVEL_NUM => (Op::INFO_LEVEL_NUM.mnemonic(), Op::INFO_LEVEL_NUM.size()),
                Op::INFO_LEVEL_ARGS => (Op::INFO_LEVEL_ARGS.mnemonic(), Op::INFO_LEVEL_ARGS.size()),
                Op::RESOLVE_CMD => (Op::RESOLVE_CMD.mnemonic(), Op::RESOLVE_CMD.size()),
                Op::ORIGIN_CMD => (Op::ORIGIN_CMD.mnemonic(), Op::ORIGIN_CMD.size()),
                Op::CLOCK_READ => (Op::CLOCK_READ.mnemonic(), Op::CLOCK_READ.size()),
                Op::YIELD => (Op::YIELD.mnemonic(), Op::YIELD.size()),
                Op::YIELD_TO_INVOKE => (Op::YIELD_TO_INVOKE.mnemonic(), Op::YIELD_TO_INVOKE.size()),
                Op::CORO_NAME => (Op::CORO_NAME.mnemonic(), Op::CORO_NAME.size()),
                Op::TCLOO_SELF => (Op::TCLOO_SELF.mnemonic(), Op::TCLOO_SELF.size()),
                Op::TCLOO_CLASS => (Op::TCLOO_CLASS.mnemonic(), Op::TCLOO_CLASS.size()),
                Op::TCLOO_NS => (Op::TCLOO_NS.mnemonic(), Op::TCLOO_NS.size()),
                Op::TCLOO_IS_OBJECT => (Op::TCLOO_IS_OBJECT.mnemonic(), Op::TCLOO_IS_OBJECT.size()),
                Op::TCLOO_NEXT => (Op::TCLOO_NEXT.mnemonic(), Op::TCLOO_NEXT.size()),
                Op::TCLOO_NEXT_CLASS => {
                    (Op::TCLOO_NEXT_CLASS.mnemonic(), Op::TCLOO_NEXT_CLASS.size())
                }
            }
        }
        let all = [
            Op::PUSH1,
            Op::PUSH4,
            Op::POP,
            Op::DUP,
            Op::LOAD_SCALAR1,
            Op::LOAD_SCALAR4,
            Op::STORE_SCALAR1,
            Op::STORE_SCALAR4,
            Op::INCR_SCALAR1,
            Op::INCR_SCALAR1_IMM,
            Op::INVOKE_STK1,
            Op::INVOKE_STK4,
            Op::EVAL_STK,
            Op::EXPR_STK,
            Op::JUMP1,
            Op::JUMP4,
            Op::JUMP_TRUE1,
            Op::JUMP_TRUE4,
            Op::JUMP_FALSE1,
            Op::JUMP_FALSE4,
            Op::ADD,
            Op::SUB,
            Op::MULT,
            Op::DIV,
            Op::MOD,
            Op::EXPON,
            Op::LSHIFT,
            Op::RSHIFT,
            Op::BITOR,
            Op::BITXOR,
            Op::BITAND,
            Op::EQ,
            Op::NEQ,
            Op::LT,
            Op::GT,
            Op::LE,
            Op::GE,
            Op::STR_EQ,
            Op::STR_NEQ,
            Op::STR_CMP,
            Op::STR_LT,
            Op::STR_GT,
            Op::STR_LE,
            Op::STR_GE,
            Op::STR_CONCAT1,
            Op::STR_LEN,
            Op::STR_INDEX,
            Op::LIST,
            Op::LIST_LENGTH,
            Op::LIST_INDEX,
            Op::LIST_INDEX_IMM,
            Op::LIST_RANGE_IMM,
            Op::LINDEX_MULTI,
            Op::APPEND_SCALAR1,
            Op::APPEND_SCALAR4,
            Op::LAPPEND_SCALAR1,
            Op::LAPPEND_SCALAR4,
            Op::APPEND_ARRAY1,
            Op::APPEND_ARRAY4,
            Op::LAPPEND_ARRAY1,
            Op::LAPPEND_ARRAY4,
            Op::RETURN_IMM,
            Op::DONE,
            Op::START_CMD,
            Op::BREAK,
            Op::CONTINUE,
            Op::BEGIN_CATCH4,
            Op::END_CATCH,
            Op::PUSH_RESULT,
            Op::PUSH_RETURN_CODE,
            Op::RETURN_CODE_BRANCH,
            Op::FOREACH_START,
            Op::FOREACH_STEP,
            Op::FOREACH_END,
            Op::FOREACH_START4,
            Op::FOREACH_STEP4,
            Op::LMAP_COLLECT,
            Op::DICT_FIRST,
            Op::DICT_NEXT,
            Op::DICT_UPDATE_START,
            Op::DICT_UPDATE_END,
            Op::DICT_EXPAND,
            Op::DICT_RECOMBINE_IMM,
            Op::DICT_RECOMBINE_STK,
            Op::DICT_GET_DEF,
            Op::JUMP_TABLE,
            Op::NOP,
            Op::UMINUS,
            Op::UPLUS,
            Op::BITNOT,
            Op::LNOT,
            Op::NOT,
            Op::LAND,
            Op::LOR,
            Op::LIST_IN,
            Op::LIST_NOT_IN,
            Op::STR_MAP,
            Op::STR_FIND,
            Op::STR_RFIND,
            Op::STR_REPLACE,
            Op::STR_TRIM,
            Op::STR_TRIM_LEFT,
            Op::STR_TRIM_RIGHT,
            Op::STR_MATCH,
            Op::STR_UPPER,
            Op::STR_LOWER,
            Op::STR_TITLE,
            Op::STR_RANGE,
            Op::STR_RANGE_IMM,
            Op::STR_REVERSE,
            Op::STR_REPEAT,
            Op::REGEXP,
            Op::STORE_STK,
            Op::LOAD_STK,
            Op::STORE_ARRAY_STK,
            Op::LOAD_ARRAY_STK,
            Op::LOAD_SCALAR_STK,
            Op::STORE_SCALAR_STK,
            Op::INCR_STK,
            Op::INCR_STK_IMM,
            Op::INCR_ARRAY_STK_IMM,
            Op::INCR_SCALAR_STK,
            Op::INCR_SCALAR_STK_IMM,
            Op::INCR_ARRAY1,
            Op::INCR_ARRAY1_IMM,
            Op::INCR_ARRAY_STK,
            Op::APPEND_STK,
            Op::LAPPEND_STK,
            Op::APPEND_ARRAY_STK,
            Op::LAPPEND_ARRAY_STK,
            Op::LAPPEND_LIST,
            Op::LAPPEND_LIST_STK,
            Op::LAPPEND_LIST_ARRAY_STK,
            Op::STORE_ARRAY1,
            Op::LOAD_ARRAY1,
            Op::STORE_ARRAY4,
            Op::LOAD_ARRAY4,
            Op::LAPPEND_LIST_ARRAY,
            Op::ARRAY_EXISTS_IMM,
            Op::ARRAY_EXISTS_STK,
            Op::ARRAY_MAKE_IMM,
            Op::ARRAY_MAKE_STK,
            Op::UNSET_STK,
            Op::UNSET_SCALAR,
            Op::UNSET_ARRAY,
            Op::UNSET_ARRAY_STK,
            Op::EXIST_ARRAY,
            Op::EXIST_ARRAY_STK,
            Op::CONST_IMM,
            Op::CONST_STK,
            Op::VARIABLE,
            Op::TAILCALL,
            Op::CONCAT_STK,
            Op::TRY_CVT_TO_NUMERIC,
            Op::VERIFY_DICT,
            Op::DICT_GET,
            Op::DICT_EXISTS,
            Op::INVOKE_REPLACE,
            Op::EXIST_STK,
            Op::EXIST_SCALAR,
            Op::DICT_SET,
            Op::DICT_UNSET,
            Op::DICT_INCR_IMM,
            Op::DICT_APPEND,
            Op::DICT_LAPPEND,
            Op::UPVAR,
            Op::NSUPVAR,
            Op::LREPLACE4,
            Op::OVER,
            Op::LSET_FLAT,
            Op::LSET_LIST,
            Op::LIST_CONCAT,
            Op::PUSH_RETURN_OPTS,
            Op::RETURN_STK,
            Op::REVERSE,
            Op::SWAP,
            Op::DICT_PUT,
            Op::ERROR_PREFIX_EQ,
            Op::JUMP_TABLE_NUM,
            Op::NUMERIC_TYPE,
            Op::TRY_CVT_TO_BOOLEAN,
            Op::STR_CLASS,
            Op::SYNTAX,
            Op::IRULE_CONTAINS,
            Op::IRULE_STARTS_WITH,
            Op::IRULE_ENDS_WITH,
            Op::IRULE_EQUALS,
            Op::IRULE_MATCHES_GLOB,
            Op::IRULE_MATCHES_REGEX,
            Op::IRULE_WORD_AND,
            Op::IRULE_WORD_OR,
            Op::IRULE_WORD_NOT,
            Op::EXPAND_START,
            Op::EXPAND_STKTOP,
            Op::INVOKE_EXPANDED,
            Op::EXPAND_DROP,
            Op::CURRENT_NAMESPACE,
            Op::INFO_LEVEL_NUM,
            Op::INFO_LEVEL_ARGS,
            Op::RESOLVE_CMD,
            Op::ORIGIN_CMD,
            Op::CLOCK_READ,
            Op::YIELD,
            Op::YIELD_TO_INVOKE,
            Op::CORO_NAME,
            Op::TCLOO_SELF,
            Op::TCLOO_CLASS,
            Op::TCLOO_NS,
            Op::TCLOO_IS_OBJECT,
            Op::TCLOO_NEXT,
            Op::TCLOO_NEXT_CLASS,
        ];
        for op in all {
            let (mnemonic, size) = touch(op);
            assert!(!mnemonic.is_empty());
            assert!((1..=9).contains(&size), "{mnemonic}: size {size}");
        }
    }

    #[test]
    fn op_from_unaryop() {
        assert_eq!(Op::from_unaryop(UnaryOp::Neg), Some(Op::UMINUS));
        assert_eq!(Op::from_unaryop(UnaryOp::WordNot), Some(Op::IRULE_WORD_NOT));
    }

    #[test]
    fn literal_table_intern() {
        let mut lit = LiteralTable::new();
        let a = lit.intern("hello");
        let b = lit.intern("world");
        let c = lit.intern("hello"); // dedup
        assert_eq!(a, 0);
        assert_eq!(b, 1);
        assert_eq!(c, 0); // same as first
        assert_eq!(lit.len(), 2);
    }

    #[test]
    fn literal_table_register() {
        let mut lit = LiteralTable::new();
        let a = lit.register("x");
        let b = lit.register("x"); // no dedup
        assert_eq!(a, 0);
        assert_eq!(b, 1);
        assert_eq!(lit.len(), 2);
    }

    #[test]
    fn local_var_table_intern() {
        let mut lvt = LocalVarTable::new(&["a", "b"]);
        assert_eq!(lvt.len(), 2);
        assert_eq!(lvt.intern("a"), 0); // pre-populated
        assert_eq!(lvt.intern("c"), 2); // new slot
        assert_eq!(lvt.entries(), &["a", "b", "c"]);
    }

    #[test]
    fn instruction_new() {
        let instr = Instruction::new(Op::PUSH1, vec![Operand::Imm(5)]);
        assert_eq!(instr.op, Op::PUSH1);
        assert_eq!(instr.offset, -1);
    }

    fn pack_stamp(pack: &str, content_hash: u64) -> tcl_runtime_api::PackFactStamp {
        tcl_runtime_api::PackFactStamp {
            pack: pack.to_owned(),
            content_hash,
            vocabulary_version: "2".to_owned(),
            overlay_generation: 9,
            evaluator_revision: 0,
        }
    }

    #[test]
    fn a_functions_rungs_are_read_off_what_it_records() {
        use tcl_runtime_api::{
            BackingKind, CommandBindingIdentity, ProcedureBindingIdentity, Rung, RungSet, SiteClaim,
        };

        let generic = RungSet::of(Rung::Generic);
        assert_eq!(FunctionAsm::default().rungs(), generic);

        let mut claimed = FunctionAsm::default();
        claimed
            .site_claims
            .push(SiteClaim::PackFacts(pack_stamp("vendor", 1)));
        assert_eq!(claimed.rungs(), generic.with(Rung::PackFacts));

        let mut aliased = FunctionAsm::default();
        aliased.site_claims.push(SiteClaim::BuiltinAlias {
            binding: CommandBindingIdentity::new("vendor::nth", "lindex"),
            facts: pack_stamp("vendor", 1),
        });
        assert_eq!(aliased.rungs(), generic.with(Rung::BuiltinAlias));

        let mut inlined = FunctionAsm::default();
        inlined
            .procedure_bindings
            .push(ProcedureBindingIdentity::new(
                "target",
                "::target",
                "",
                "return OLD",
            ));
        assert_eq!(inlined.rungs(), generic.with(Rung::ReferenceBody));

        // A reference-body claim is rung 3 whatever else the function records.
        let mut referenced = FunctionAsm::default();
        referenced.site_claims.push(SiteClaim::ReferenceBody {
            procedure: ProcedureBindingIdentity::new(
                "vendor::double",
                "::vendor::double",
                "x",
                "x",
            ),
            backing: BackingKind::TclBody,
            facts: pack_stamp("vendor", 1),
        });
        assert_eq!(referenced.rungs(), generic.with(Rung::ReferenceBody));

        let mut specialised = FunctionAsm::default();
        specialised
            .command_bindings
            .push(CommandBindingIdentity::new("llength", "llength"));
        assert_eq!(specialised.rungs(), generic.with(Rung::ShippedBacking));

        let mut everything = claimed.clone();
        everything.site_claims.extend(aliased.site_claims);
        everything.procedure_bindings = inlined.procedure_bindings;
        everything.command_bindings = specialised.command_bindings;
        assert_eq!(everything.rungs(), RungSet::ALL);
    }

    #[test]
    fn a_modules_claimed_packs_are_every_functions_stamps_sorted_and_once() {
        use tcl_runtime_api::SiteClaim;

        let claiming = |stamps: &[(&str, u64)]| {
            let mut function = FunctionAsm::default();
            for (pack, hash) in stamps {
                function
                    .site_claims
                    .push(SiteClaim::PackFacts(pack_stamp(pack, *hash)));
            }
            function
        };
        let module = ModuleAsm {
            profile: tcl_dialect::DialectProfile::plain_tcl(),
            source: String::new(),
            source_namespace: String::new(),
            plain_command_dispatch: false,
            top_level: claiming(&[("b", 2), ("a", 1)]),
            top_level_body: claiming(&[("d", 4), ("b", 2)]),
            procedures: HashMap::from([
                ("::p".to_owned(), claiming(&[("c", 3), ("a", 1)])),
                ("::q".to_owned(), FunctionAsm::default()),
            ]),
            procedure_provenance: HashMap::new(),
            manifest: None,
        };
        assert_eq!(
            module.claimed_packs(),
            vec![
                pack_stamp("a", 1),
                pack_stamp("b", 2),
                pack_stamp("c", 3),
                pack_stamp("d", 4)
            ]
        );

        let bare = ModuleAsm {
            top_level: FunctionAsm::default(),
            top_level_body: FunctionAsm::default(),
            procedures: HashMap::new(),
            ..module
        };
        assert!(bare.claimed_packs().is_empty());
    }
}
