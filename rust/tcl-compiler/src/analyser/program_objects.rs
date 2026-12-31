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

//! One analysis that knows the objects of a whole program.
//!
//! The editor features read the class tables of a document. In a program of
//! several files a class, its `oo::define` extensions, its subclasses and the
//! procedures that return its objects are written in different ones, so the
//! records of the other files are joined into the document's own table.
//!
//! The diagnostics join the same records in a way that loosens every check
//! (`diagnostics/var_command/foreign_classes.rs`). An editor wants the class
//! as it most likely is, so here an `unexport` and a `deletemethod` count.
//! Nothing says which file runs last, so `export` wins over `unexport`.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::Arc;

use tcl_lexer::Span;
use tcl_registry::definer::DeclaredMemberVisibility;

use super::state::Analyser;
use super::types::{
    AnalysisResult, ClassDef, HierarchyCache, InstanceCommandBinding, MethodDef, WorkspaceClassDefs,
};
use crate::object_types::ProgramObjects;

/// A place in another file: no offset of this one is inside.
const ELSEWHERE: Span = Span::new(u32::MAX, u32::MAX);

/// Whether `span` is a place in this document and not one that
/// [`Analyser::analyse_in_program`] took from another file.
#[must_use]
pub fn is_in_this_document(span: Span) -> bool {
    span.start() != ELSEWHERE.start()
}

impl Analyser {
    /// [`Self::analyse`] of one file of a program. The class table of the
    /// result also holds the classes of `program`; the places in their records
    /// are outside this document ([`is_in_this_document`]).
    #[must_use]
    pub fn analyse_in_program(
        mut self,
        source: &str,
        dialect: &str,
        program: &Arc<ProgramObjects>,
    ) -> AnalysisResult {
        self.program_objects = Some(Arc::clone(program));
        let mut result = self.analyse(source, dialect).clone();
        join_class_objects(&mut result, program);
        for (name, class) in &program.commands {
            result
                .instance_command_bindings
                .push(InstanceCommandBinding {
                    qualified_name: name.clone(),
                    class_q: class.clone(),
                    creation_offset: 0,
                    definite: false,
                });
        }
        result.hierarchy_cache = HierarchyCache::default();
        result
    }
}

/// Join the classes of other files, and what `oo::objdefine` gives them there,
/// into `result`.
pub(super) fn join_class_objects(result: &mut AnalysisResult, program: &ProgramObjects) {
    join_classes(&mut result.all_classes, &program.classes);
    for (class, methods) in &program.class_object_methods {
        let known = result.object_methods.entry(class.clone()).or_default();
        known.extend(methods.iter().cloned().map(|mut method| {
            move_elsewhere(&mut method.def);
            method.objdefine_offset = ELSEWHERE.start();
            method
        }));
    }
}

/// Join the records of other files into `classes`.
pub fn join_classes<S: BuildHasher>(
    classes: &mut HashMap<String, ClassDef, S>,
    others: &WorkspaceClassDefs,
) {
    for (name, records) in others {
        let local = classes.get(name);
        let created_here = local.is_some_and(|class| !class.via_define);
        let creations = records.iter().filter(|class| !class.via_define).count();
        // Another file with a class of the same name is another program.
        if created_here && creations > 0 {
            continue;
        }
        let lead = records.iter().position(|class| !class.via_define);
        let mut joined = match (local, lead) {
            (Some(local), _) => local.clone(),
            (None, Some(lead)) => from_elsewhere(&records[lead]),
            (None, None) => continue,
        };
        let led_by_record = local.is_none();
        for (index, record) in records.iter().enumerate() {
            if !(led_by_record && Some(index) == lead) {
                add(&mut joined, from_elsewhere(record));
            }
        }
        joined.member_set_incomplete |= creations > 1;
        settle_visibility(&mut joined);
        classes.insert(name.clone(), joined);
    }
}

fn from_elsewhere(record: &ClassDef) -> ClassDef {
    let mut class = record.clone();
    class.name_span = ELSEWHERE;
    class.body_span = ELSEWHERE;
    class.creation_offset = None;
    class.renamed_members.clear();
    class
        .methods
        .values_mut()
        .chain(class.class_methods.values_mut())
        .chain(class.constructors.iter_mut())
        .chain(class.destructor.iter_mut())
        .for_each(move_elsewhere);
    for property in class.properties.values_mut() {
        property.name_span = ELSEWHERE;
        property.accessor_bodies.clear();
    }
    class
}

fn move_elsewhere(method: &mut MethodDef) {
    method.name_span = ELSEWHERE;
    method.body_span = ELSEWHERE;
}

/// Add what `other` says about the same class.
fn add(class: &mut ClassDef, other: ClassDef) {
    for record in &other.retracted_members {
        record.side.table(class).remove(&record.member);
    }
    if class.via_define && !other.via_define {
        class.metaclass = other.metaclass;
        class.metaclass_provenance = other.metaclass_provenance;
        class.doc = other.doc;
        class.via_define = false;
    }
    for (name, method) in other.methods {
        class.methods.entry(name).or_insert(method);
    }
    for (name, method) in other.class_methods {
        class.class_methods.entry(name).or_insert(method);
    }
    for (name, property) in other.properties {
        class.properties.entry(name).or_insert(property);
    }
    if class.constructors.is_empty() {
        class.constructors = other.constructors;
    }
    if class.destructor.is_none() {
        class.destructor = other.destructor;
    }
    for (ours, theirs) in [
        (&mut class.superclasses, other.superclasses),
        (&mut class.mixins, other.mixins),
        (&mut class.variables, other.variables),
        (&mut class.filters, other.filters),
        (&mut class.class_filters, other.class_filters),
        (
            &mut class.class_object_relations,
            other.class_object_relations,
        ),
        (&mut class.class_forwards, other.class_forwards),
    ] {
        for name in theirs {
            if !ours.contains(&name) {
                ours.push(name);
            }
        }
    }
    class.exports.extend(other.exports);
    class.unexports.extend(other.unexports);
    class.class_exports.extend(other.class_exports);
    class.class_unexports.extend(other.class_unexports);
    class.inheritance_unknown |= other.inheritance_unknown;
    class.member_set_incomplete |= other.member_set_incomplete;
}

fn settle_visibility(class: &mut ClassDef) {
    for (methods, exports, unexports) in [
        (&mut class.methods, &class.exports, &mut class.unexports),
        (
            &mut class.class_methods,
            &class.class_exports,
            &mut class.class_unexports,
        ),
    ] {
        unexports.retain(|name| !exports.contains(name));
        for (name, method) in methods {
            if method.visibility == DeclaredMemberVisibility::Private.as_str() {
                continue;
            }
            if exports.contains(name) {
                let public = DeclaredMemberVisibility::Public.as_str();
                public.clone_into(&mut method.visibility);
            } else if unexports.contains(name) {
                let unexported = DeclaredMemberVisibility::Unexported.as_str();
                unexported.clone_into(&mut method.visibility);
            }
        }
    }
}
