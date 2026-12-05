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

//! Compile-time evaluator for `[subst -nocommands {template}]`.
//!
//! Used by the lowering hook when we see a `proc $var [subst
//! -nocommands {…}]` shape and want to materialise the body string
//! at compile time instead of deferring to the runtime interpreter.
//!
//! The template's structure is the registry's template-word plan
//! (`docs/design/compiler/value-transfers.md` § *The template-word plan*):
//! the reads it performs outside any script region, and the backslash
//! escapes that materialise. This file only renders that plan over a
//! const-map, matching `tclsh`'s `subst -nocommands`:
//!
//! * a `$var` / `${var}` read takes the const-map's value; a miss refuses
//!   the whole evaluation by returning `None` (the caller keeps the dynamic
//!   dispatch path in that case);
//! * an escape decodes through [`tcl_lexer::backslash_subst`] (`\n \t \xNN
//!   \uNNNN`, octal and continuation-line forms);
//! * `[` and `]` are ordinary characters under `-nocommands`, copied
//!   verbatim while a read or escape inside them still substitutes;
//! * an array read (`$a(b)`), a namespace-qualified one (`$::ns::var`), and
//!   any script region — an array index runs its `[…]` whatever the switches
//!   say — are refused.

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::BuildHasher;

use tcl_registry::value_transfer::TemplateWordPlan;

/// Render a `subst -nocommands` template at compile time from its plan.
///
/// `template` is the braced word's content and `plan` the plan over it,
/// whose spans count the opening brace. Returns the substituted string, or
/// `None` if any condition above refuses the evaluation. Refusal is always
/// safe — the caller falls back to runtime dispatch, preserving the
/// original semantics.
///
/// *`const_map`* maps variable names (without the leading `$`) to their
/// literal string values; `${foo}` and `$foo` read the same name.
#[must_use]
pub fn subst_nocommands<S: BuildHasher>(
    template: &str,
    plan: &TemplateWordPlan,
    const_map: &HashMap<String, String, S>,
) -> Option<String> {
    if !plan.braced || plan.dynamic || !plan.script_regions.is_empty() {
        return None;
    }
    // The plan's spans count the opening brace; the content does not.
    let content = |span: tcl_lexer::Span| -> Option<(usize, usize)> {
        Some((
            usize::try_from(span.start().checked_sub(1)?).ok()?,
            usize::try_from(span.end().checked_sub(1)?).ok()?,
        ))
    };
    let mut pieces: Vec<(usize, usize, Cow<'_, str>)> =
        Vec::with_capacity(plan.reads.len() + plan.escapes.len());
    for read in &plan.reads {
        if read.element.is_some() || tcl_syntax::naming::is_qualified(read.name.as_bytes()) {
            return None;
        }
        let (start, end) = content(read.span)?;
        pieces.push((start, end, Cow::Borrowed(const_map.get(&read.name)?)));
    }
    for &escape in &plan.escapes {
        let (start, end) = content(escape)?;
        pieces.push((
            start,
            end,
            tcl_lexer::backslash_subst(template.get(start..end)?),
        ));
    }
    pieces.sort_by_key(|&(start, end, _)| (start, end));
    let mut out = String::with_capacity(template.len());
    let mut at = 0;
    for (start, end, value) in pieces {
        out.push_str(template.get(at..start)?);
        out.push_str(&value);
        at = end;
    }
    out.push_str(template.get(at..)?);
    Some(out)
}
