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

//! Analysis adapter for the shared base32 codec.

use tcl_cmd_core::base32::{self, Alphabet};

use crate::types::TclType;

use super::CommandSemantics;
use super::answers::{DependencyEvidence, EvalAnswer, TransferAnswer};
use super::builtins::{exact_operands, pure_outcome, result_type_transfer};
use super::const_ops::{ConstOps, ConstValue, Needs, Representation};
use super::context::Budget;
use super::decline::DeclineReason;
use super::inputs::{AnalysisInputs, FactDomain};
use super::route::{EvalRoute, NativeEvalId};

/// Revision of the source base32 adapter.
const REVISION: u64 = 1;

/// `base32::encode`, `base32::decode` and their `base32::hex` twins on the
/// direct route over `tcl_cmd_core::base32`. An encoding reads its word a
/// byte per character and declines a character past U+00FF, which tcllib
/// 2.0 encodes as its UTF-8 bytes under every release from 8.5 alike
/// (`base32::encode "€"` is `4KBKY===` on tclsh 8.5.19 to 9.1.0), a
/// reading the core does not model; a decoding answers a canonical encoding
/// only and declines the rest, which the package raises for or its two
/// implementations read apart. A non-ASCII word is admitted only where the
/// target decodes source as UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base32Semantics {
    id: NativeEvalId,
    alphabet: Alphabet,
    decodes: bool,
}

impl Base32Semantics {
    /// Configure a package's route over the shared base32 core.
    #[must_use]
    pub const fn new(id: NativeEvalId, alphabet: Alphabet, decodes: bool) -> Self {
        Self {
            id,
            alphabet,
            decodes,
        }
    }

    /// The axes the core reads.
    pub const NEEDS: Needs = Needs::SOURCE_ENCODING;

    /// The type of the result: the packages' decode builds a byte array.
    const fn result_type(self) -> TclType {
        if self.decodes {
            TclType::ByteArray
        } else {
            TclType::String
        }
    }

    fn run(self, text: &str) -> Option<ConstValue> {
        if self.decodes {
            let bytes = base32::decode(text, self.alphabet).ok()?;
            let chars: String = bytes.iter().copied().map(char::from).collect();
            Some(ConstValue::bytes(
                chars.as_bytes(),
                Representation::ByteArray,
            ))
        } else {
            let bytes = text
                .chars()
                .map(|c| u8::try_from(u32::from(c)).ok())
                .collect::<Option<Vec<u8>>>()?;
            Some(ConstValue::text(&base32::encode(&bytes, self.alphabet)))
        }
    }
}

impl CommandSemantics for Base32Semantics {
    fn identity(&self) -> &'static str {
        self.id.as_str()
    }

    fn route(&self) -> EvalRoute {
        EvalRoute::Direct { id: self.id }
    }

    fn transfer(
        &self,
        domain: FactDomain,
        _input: &dyn AnalysisInputs,
        _budget: &mut Budget,
    ) -> TransferAnswer {
        result_type_transfer(domain, self.result_type())
    }

    fn evaluate(&self, input: &dyn AnalysisInputs, budget: &mut Budget) -> EvalAnswer {
        let view = input.invocation();
        let values = match exact_operands(input, view.argument_offset..view.operands.len()) {
            Ok(values) => values,
            Err(answer) => return answer,
        };
        // A wrong word count is the procedure's own `wrong # args` error.
        let [word] = values.as_slice() else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        let mut ops = match ConstOps::admit(input.context(), budget, Self::NEEDS) {
            Ok(ops) => ops,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        let target = *ops.target();
        let text = match ops.admissible_text(word) {
            Ok(text) => text,
            Err(reason) => return EvalAnswer::Declined(reason),
        };
        // Linear in the word: charged before the core runs.
        if let Err(reason) = ops.charge(u64::try_from(text.len()).unwrap_or(u64::MAX)) {
            return EvalAnswer::Declined(reason);
        }
        let Some(value) = self.run(&text) else {
            return EvalAnswer::Declined(DeclineReason::Unsupported);
        };
        match ops.take(value) {
            Ok(value) => pure_outcome(
                self.id,
                REVISION,
                value,
                self.result_type(),
                DependencyEvidence {
                    release: target.release,
                    ..DependencyEvidence::default()
                },
            ),
            Err(reason) => EvalAnswer::Declined(reason),
        }
    }
}
