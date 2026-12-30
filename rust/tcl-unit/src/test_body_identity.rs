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

//! Test fixtures that select an authored body by its label.

use std::borrow::Cow;
use tcl_binding::command_binding::ir::ProcedureId;

/// A body row that carries the label a fixture names it by.
pub trait FixtureBodyLabel {
    /// The label a fixture names this body by.
    fn fixture_label(&self) -> Cow<'_, str>;
}
impl FixtureBodyLabel for tcl_binding::command_binding::ir::Procedure {
    fn fixture_label(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.qualified_name)
    }
}
impl FixtureBodyLabel for tcl_binding::command_binding::ir::MethodDef {
    fn fixture_label(&self) -> Cow<'_, str> {
        Cow::Owned(self.reporting_label())
    }
}
impl FixtureBodyLabel for crate::compilation_unit::FunctionUnit {
    fn fixture_label(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}
impl FixtureBodyLabel for super::ProcSummary {
    fn fixture_label(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.qualified_name)
    }
}

impl FixtureBodyLabel for tcl_binding::command_binding::cfg::Function {
    fn fixture_label(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.name)
    }
}
impl<T: FixtureBodyLabel> FixtureBodyLabel for tcl_core_types::Shared<T> {
    fn fixture_label(&self) -> Cow<'_, str> {
        (**self).fixture_label()
    }
}
impl FixtureBodyLabel for super::MethodSummary {
    fn fixture_label(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.base.qualified_name)
    }
}

/// The ID of the one body labelled `label`.
///
/// # Panics
/// When no body or more than one body carries the label.
pub fn fixture_id<'a, T: FixtureBodyLabel + 'a>(
    rows: impl IntoIterator<Item = (&'a ProcedureId, &'a T)>,
    label: &str,
) -> ProcedureId {
    fixture_id_if_present(rows, label)
        .unwrap_or_else(|| panic!("authored fixture body {label:?} absent"))
}
/// The ID of the body labelled `label`, if there is one.
///
/// # Panics
/// When more than one body carries the label.
pub fn fixture_id_if_present<'a, T: FixtureBodyLabel + 'a>(
    rows: impl IntoIterator<Item = (&'a ProcedureId, &'a T)>,
    label: &str,
) -> Option<ProcedureId> {
    let mut matching = rows
        .into_iter()
        .filter(|(_, body)| body.fixture_label() == label);
    let first = matching.next().map(|(id, _)| *id);
    assert!(
        matching.next().is_none(),
        "authored fixture body {label:?} ambiguous"
    );
    first
}

/// The procedure summary labelled `label`.
#[must_use]
pub fn fixture_proc<'a>(
    analysis: &'a super::InterproceduralAnalysis,
    label: &str,
) -> Option<&'a super::ProcSummary> {
    let id = fixture_id_if_present(&analysis.procedures, label)?;
    analysis.procedures.get(&id)
}
/// The qualified names of the bodies `edges` name.
#[must_use]
pub fn edge_labels(
    analysis: &super::InterproceduralAnalysis,
    edges: &[ProcedureId],
) -> Vec<String> {
    edges
        .iter()
        .map(|id| {
            analysis
                .procedures
                .get(id)
                .map(|body| body.qualified_name.clone())
                .or_else(|| {
                    analysis
                        .methods
                        .get(id)
                        .map(|body| body.base.qualified_name.clone())
                })
                .expect("fixture edge retains its exact body summary")
        })
        .collect()
}
