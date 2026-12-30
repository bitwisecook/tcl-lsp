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
//! The constructor that `Class new ...` or `Class create name ...` runs.

use tcl_binding::declarations::MethodDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_registry::definer::ManufacturerMethod;

use crate::call_resolution::{CallResolution, resolve_class_target_at};

/// A constructor call as written.
#[derive(Clone, Copy, Debug)]
pub struct CalledConstructor<'a> {
    /// The class whose constructor runs, which may be an ancestor.
    pub provider: &'a str,
    pub constructor: &'a MethodDef,
    pub manufacturer: &'static ManufacturerMethod,
}

/// The constructor run by the call whose `new` or `create` word holds
/// `offset`. A class without any constructor gives none.
#[must_use]
pub fn called_constructor_at<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    resolution: CallResolution<'_>,
    offset: u32,
) -> Option<CalledConstructor<'a>> {
    let registry = analysis.resolved_registry()?;
    let mut call = None;
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            if let ([head, word, ..], [name, method, ..]) =
                (command.argv.as_slice(), command.texts.as_slice())
                && word.span.start() <= offset
                && offset < word.span.end()
            {
                call = registry
                    .manufacturer_method(method)
                    .map(|manufacturer| (head.span.start(), name.clone(), manufacturer));
            }
            call.is_some()
        },
    );
    let (head, name, manufacturer) = call?;
    let (class, _) = resolve_class_target_at(analysis, source, resolution, head, &name)?;
    let provider = analysis
        .class_hierarchy()
        .constructor_provider(class, source)?;
    let (provider, class) = analysis.all_classes.get_key_value(provider)?;
    Some(CalledConstructor {
        provider,
        constructor: class.constructors.last()?,
        manufacturer,
    })
}
