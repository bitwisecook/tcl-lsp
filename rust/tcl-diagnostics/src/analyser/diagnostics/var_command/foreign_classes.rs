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

//! Classes other documents write, folded into the object-dispatch checks
//! (#2613).
//!
//! `lib.tcl` creates `Store`; `app.tcl` sources it and calls `[Store new]
//! nosuch`. tclsh 8.6.18 / 9.0.4 fail that call with `unknown method
//! "nosuch": must be destroy or put`, and `$s put` with `wrong # args`, yet
//! a walk of `app.tcl` alone has no record of `Store`. A host that holds the
//! workspace hands the analyser every foreign record
//! ([`tcl_binding::declarations::WorkspaceClassDefs`]); for the length of the
//! object-dispatch checks the analyser folds them into `all_classes`, so
//! W308, the method-arity check and the property checks read one view
//! whatever file wrote the class.
//!
//! The fold is conservative, because the order other files load in is not
//! known:
//!
//! * A class this document creates is checked against its own record alone,
//!   as before any workspace view existed.
//! * A class created in more than one other place is re-created; its view
//!   keeps every member but abstains on existence, visibility and arity.
//! * A class no seen document creates (only `oo::define` stubs) is left out
//!   unless this document holds a record of its own.
//! * Every other record a class has (an `oo::define` stub in another file,
//!   or a stub here extending a foreign class) is *added*: members, exports
//!   and properties join, a retraction or `unexport` is ignored, so the view
//!   holds at least every member the class really has. A member two records
//!   declare abstains on arity, two different superclass or mixin lists
//!   make the inheritance unknown, and every member is treated as exported.
//! * Spans in a foreign record index another document, so they are moved
//!   out of this one's range, and a foreign constructor (whose emptiness
//!   decides its arity and needs that document's text) and a foreign
//!   `forward` target (resolved in that document's namespace) are dropped.
//!
//! The fold is undone before the walk goes on, so nothing else in the
//! analysis — symbols, references, outline — sees a foreign record.

use std::collections::HashSet;
use std::sync::Arc;

use tcl_lexer::Span;

use crate::analyser::state::Analyser;
use tcl_binding::declarations::{ClassDef, MethodDef};

/// What [`Analyser::admit_foreign_classes`] replaced, for
/// [`Analyser::restore_local_classes`].
pub(super) type DisplacedClasses = Vec<(String, Option<ClassDef>)>;

/// A span no offset of this document reaches.
const ELSEWHERE: Span = Span::new(u32::MAX, u32::MAX);
const NAMED_ELSEWHERE: Span = Span::new(u32::MAX - 1, u32::MAX - 1);

impl Analyser {
    /// Fold the workspace's foreign class records into `all_classes`,
    /// returning what was displaced.
    pub(super) fn admit_foreign_classes(&mut self) -> DisplacedClasses {
        let Some(foreign) = self.workspace_class_defs.clone() else {
            return Vec::new();
        };
        let mut displaced = Vec::new();
        for (qname, records) in foreign.iter() {
            let local = self
                .result
                .all_classes
                .get(qname)
                .or_else(|| self.result.external_class_contributions.get(qname));
            let Some(view) = foreign_class_view(local, records) else {
                continue;
            };
            let previous = self.result.all_classes.insert(qname.clone(), view);
            displaced.push((qname.clone(), previous));
        }
        displaced
    }

    /// Undo [`Self::admit_foreign_classes`].
    pub(super) fn restore_local_classes(&mut self, displaced: DisplacedClasses) {
        for (qname, previous) in displaced {
            match previous {
                Some(local) => {
                    self.result.all_classes.insert(qname, local);
                }
                None => {
                    self.result.all_classes.remove(&qname);
                }
            }
        }
    }
}

/// The record the object-dispatch checks read for one class: this
/// document's own record `local`, if any, joined with the `foreign` ones.
fn foreign_class_view(local: Option<&ClassDef>, foreign: &[Arc<ClassDef>]) -> Option<ClassDef> {
    // A class this document creates keeps its own record: another file
    // reusing the name must not loosen the checks here.
    if local.is_some_and(|c| !c.via_define) {
        return None;
    }
    let creations = foreign.iter().filter(|c| !c.via_define).count();
    // Lead with this document's record, else the foreign creation record,
    // so the view's identity and metaclass are the class's own.
    let (mut view, lead) = if let Some(local) = local {
        (local.clone(), None)
    } else {
        let creation = foreign.iter().position(|c| !c.via_define)?;
        (from_elsewhere(&foreign[creation]), Some(creation))
    };
    let mut shared: HashSet<(bool, String)> = HashSet::new();
    let mut joined = false;
    for (i, record) in foreign.iter().enumerate() {
        if Some(i) == lead {
            continue;
        }
        absorb_additively(&mut view, &from_elsewhere(record), &mut shared);
        joined = true;
    }
    if joined {
        loosen_after_join(&mut view, &shared);
    }
    if creations > 1 {
        // Re-created: which definition a call meets is not knowable.
        view.member_set_incomplete = true;
        for md in view
            .methods
            .values_mut()
            .chain(view.class_methods.values_mut())
        {
            md.params_computed = true;
        }
    }
    Some(view)
}

/// `record` with every span moved out of this document's range and the
/// facts that need its own document's text or namespace dropped.
fn from_elsewhere(record: &ClassDef) -> ClassDef {
    let mut out = record.clone();
    out.name_span = Span::new(0, 0);
    out.body_span = ELSEWHERE;
    out.constructors.clear();
    out.destructor = None;
    for md in out
        .methods
        .values_mut()
        .chain(out.class_methods.values_mut())
    {
        relocate_method(md);
    }
    for property in out.properties.values_mut() {
        property.name_span = ELSEWHERE;
    }
    out
}

/// A foreign member's spans and `forward` target, made safe to read here.
///
/// Equal name and body spans mark a member without a body of its own, so only
/// those stay equal.
fn relocate_method(md: &mut MethodDef) {
    let bodiless = md.forward_target.is_some() || md.name_span == md.body_span;
    md.name_span = if bodiless { ELSEWHERE } else { NAMED_ELSEWHERE };
    md.body_span = ELSEWHERE;
    md.forward_target = None;
}

/// Add `other`'s declarations to `view` without taking any away, recording
/// every member both declare in `shared`.
fn absorb_additively(view: &mut ClassDef, other: &ClassDef, shared: &mut HashSet<(bool, String)>) {
    for (class_side, table, theirs) in [
        (false, &mut view.methods, &other.methods),
        (true, &mut view.class_methods, &other.class_methods),
    ] {
        for (name, md) in theirs {
            if table.contains_key(name) {
                shared.insert((class_side, name.clone()));
            } else {
                table.insert(name.clone(), md.clone());
            }
        }
    }
    for (name, property) in &other.properties {
        view.properties
            .entry(name.clone())
            .or_insert_with(|| property.clone());
    }
    for (ours, theirs) in [
        (&mut view.superclasses, &other.superclasses),
        (&mut view.mixins, &other.mixins),
    ] {
        if theirs.is_empty() {
            continue;
        }
        if ours.is_empty() {
            ours.clone_from(theirs);
        } else if ours != theirs {
            view.inheritance_unknown = true;
        }
    }
    for (ours, theirs) in [
        (&mut view.filters, &other.filters),
        (&mut view.class_filters, &other.class_filters),
        (&mut view.variables, &other.variables),
        (
            &mut view.class_object_relations,
            &other.class_object_relations,
        ),
    ] {
        for name in theirs {
            if !ours.contains(name) {
                ours.push(name.clone());
            }
        }
    }
    view.inheritance_unknown |= other.inheritance_unknown;
    view.member_set_incomplete |= other.member_set_incomplete;
}

/// After a join: a member two records declare abstains on arity, and every
/// member is exported, since which record ran last is not known.
fn loosen_after_join(view: &mut ClassDef, shared: &HashSet<(bool, String)>) {
    for (class_side, table) in [(false, &mut view.methods), (true, &mut view.class_methods)] {
        for (name, md) in table.iter_mut() {
            if shared.contains(&(class_side, name.clone())) {
                md.params_computed = true;
            }
            "public".clone_into(&mut md.visibility);
        }
    }
    let instance: Vec<String> = view.methods.keys().cloned().collect();
    view.unexports.clear();
    view.exports.extend(instance);
    let class_side: Vec<String> = view.class_methods.keys().cloned().collect();
    view.class_unexports.clear();
    view.class_exports.extend(class_side);
}
