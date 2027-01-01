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
//! ([`crate::analyser::types::WorkspaceClassDefs`]); for the length of the
//! object-dispatch checks the analyser folds them into `all_classes`, so
//! W308, the method-arity check and the property checks read one view
//! whatever file wrote the class.
//!
//! The fold is conservative, because the order other files load in is not
//! known:
//!
//! * A class this document creates is checked against its own record and the
//!   `oo::define` extensions of other files. A file that creates a class of
//!   the same name is left out.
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
use crate::analyser::types::{ClassDef, MethodDef};

/// What [`Analyser::admit_foreign_classes`] replaced, for
/// [`Analyser::restore_local_classes`].
pub(super) type DisplacedClasses = Vec<(String, Option<ClassDef>)>;

/// A span no offset of this document reaches.
const ELSEWHERE: Span = Span::new(u32::MAX, u32::MAX);

impl Analyser {
    /// Fold the workspace's foreign class records into `all_classes`,
    /// returning what was displaced.
    pub(super) fn admit_foreign_classes(&mut self) -> DisplacedClasses {
        // Collected again for the classes of this view.
        self.computed_definitions.take();
        let Some(foreign) = self.workspace_class_defs.clone() else {
            return Vec::new();
        };
        let mut displaced = Vec::new();
        for (qname, records) in foreign.iter() {
            let Some(view) = foreign_class_view(self.result.all_classes.get(qname), records) else {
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
    if let Some(local) = local.filter(|class| !class.via_define) {
        return extended_elsewhere(local, foreign);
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

/// The class `local` that this document creates, with what `oo::define` adds to
/// it in other files. Another file that creates a class of this name is
/// another program, so its record must not loosen the checks here.
fn extended_elsewhere(local: &ClassDef, foreign: &[Arc<ClassDef>]) -> Option<ClassDef> {
    let mut extensions = foreign.iter().filter(|class| class.via_define).peekable();
    extensions.peek()?;
    let mut view = local.clone();
    let mut shared = HashSet::new();
    for record in extensions {
        absorb_additively(&mut view, &from_elsewhere(record), &mut shared);
        view.exports.extend(record.exports.iter().cloned());
        view.class_exports
            .extend(record.class_exports.iter().cloned());
    }
    for (class_side, name) in &shared {
        let methods = if *class_side {
            &mut view.class_methods
        } else {
            &mut view.methods
        };
        if let Some(method) = methods.get_mut(name) {
            method.params_computed = true;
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
    out.creation_offset = None;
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
fn relocate_method(md: &mut MethodDef) {
    md.name_span = ELSEWHERE;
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
        (&mut view.class_forwards, &other.class_forwards),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyser::types::WorkspaceClassDefs;

    fn analyse(source: &str) -> crate::analyser::AnalysisResult {
        Analyser::new().analyse(source, "tcl9.0")
    }

    fn classes(source: &str) -> std::collections::HashMap<String, ClassDef> {
        analyse(source).all_classes
    }

    /// Diagnostic codes `app` draws with `lib`'s classes in the workspace.
    fn codes_with(lib: &[&str], app: &str) -> Vec<(String, u32)> {
        let mut foreign = WorkspaceClassDefs::new();
        for source in lib {
            for (qname, class) in classes(source) {
                foreign.entry(qname).or_default().push(Arc::new(class));
            }
        }
        let result = Analyser::new()
            .with_workspace_class_defs(Some(Arc::new(foreign)))
            .analyse(app, "tcl9.0");
        let mut codes: Vec<(String, u32)> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "W307" | "W308" | "E002" | "E003" | "E005"))
            .map(|d| {
                let line = u32::try_from(app[..d.span.start() as usize].matches('\n').count())
                    .unwrap_or(u32::MAX)
                    + 1;
                (d.code.as_str().to_owned(), line)
            })
            .collect();
        codes.sort();
        codes
    }

    const STORE: &str = "oo::class create Store {\n    method put {k} { return $k }\n}\n";

    /// tclsh 8.6.18 / 9.0.4: `unknown method "nosuch": must be destroy or
    /// put` and `wrong # args: should be "::oo::Obj22 put k"`.
    #[test]
    fn an_instance_of_a_foreign_class_is_checked() {
        let app = "source lib.tcl\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n";
        assert_eq!(
            codes_with(&[STORE], app),
            vec![("E002".to_owned(), 5), ("W308".to_owned(), 4)]
        );
        // With no workspace view the instance stays unchecked.
        assert!(
            !Analyser::new()
                .analyse(app, "tcl9.0")
                .diagnostics
                .iter()
                .any(|d| matches!(d.code.as_str(), "W308" | "E002"))
        );
    }

    /// The per-item path the language server runs reads the same view.
    #[test]
    fn the_per_item_path_checks_a_foreign_instance_too() {
        let mut foreign = WorkspaceClassDefs::new();
        for (qname, class) in classes(STORE) {
            foreign.entry(qname).or_default().push(Arc::new(class));
        }
        let app = "source lib.tcl\nset s [Store new]\n$s put a\n$s nosuch\n$s put\n";
        let result = Analyser::new()
            .with_workspace_class_defs(Some(Arc::new(foreign)))
            .analyse_per_item(app, "tcl9.0");
        let mut codes: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .filter(|c| matches!(*c, "W308" | "E002"))
            .collect();
        codes.sort_unstable();
        assert_eq!(codes, ["E002", "W308"]);
    }

    /// A correct call alone draws neither W308 nor W307 (#2609).
    #[test]
    fn a_correct_call_on_a_foreign_instance_is_clean() {
        assert_eq!(
            codes_with(&[STORE], "source lib.tcl\nset s [Store new]\n$s put a\n"),
            Vec::new()
        );
    }

    /// The abstentions the same-file check keeps hold for a foreign class: an
    /// `unknown` handler, a superclass no document writes, a filter, a class
    /// created twice, and an extension that only exists as `oo::define`.
    #[test]
    fn a_foreign_class_keeps_every_abstention() {
        let app = "set s [Store new]\n$s nosuch\n$s put\n";
        for lib in [
            "oo::class create Store { method put {k} {}; method unknown {args} {} }\n",
            "oo::class create Store { superclass Elsewhere; method put {k} {} }\n",
            "oo::class create Store { method put {k} {}; filter f; method f {args} { next {*}$args } }\n",
        ] {
            assert_eq!(
                codes_with(&[lib], app),
                vec![("E002".to_owned(), 3)],
                "{lib}"
            );
        }
        assert_eq!(
            codes_with(
                &[STORE, "oo::class create Store { method put {a b} {} }\n"],
                app
            ),
            Vec::new(),
            "re-created in another file"
        );
        assert_eq!(
            codes_with(&["oo::define Store { method put {k} {} }\n"], app),
            Vec::new(),
            "no seen document creates the class"
        );
    }

    /// A class this document creates is checked against its own definition,
    /// as before any workspace view existed: another file reusing the name
    /// (test fixtures, examples) must not switch the checks off here.
    #[test]
    fn a_locally_created_class_ignores_a_foreign_namesake() {
        let app = "oo::class create Store { method put {k} {} }\nset s [Store new]\n$s put a b\n$s nosuch\n";
        let other = "oo::class create Store { method put {a b} {}; method nosuch {} {} }\n";
        let expected = vec![("E003".to_owned(), 3), ("W308".to_owned(), 4)];
        assert_eq!(codes_with(&[], app), expected);
        assert_eq!(codes_with(&[other], app), expected);
    }

    /// An `oo::define` in a third file adds a member and a property; an
    /// `unexport` there is ignored, since load order is unknown.
    #[test]
    fn a_foreign_extension_adds_members_but_takes_none_away() {
        let ext = "oo::define Store { method extra {} {}; unexport put }\n";
        let app = "set s [Store new]\n$s extra\n$s put a\n$s nosuch\n";
        assert_eq!(codes_with(&[STORE, ext], app), vec![("W308".to_owned(), 4)]);
    }

    /// A class this document extends with `oo::define` and another creates
    /// reads as one class: the creation's members are not missing.
    #[test]
    fn a_local_extension_of_a_foreign_class_sees_its_members() {
        let app = "oo::define Store { method extra {} {} }\nset s [Store new]\n$s put a\n$s extra\n$s nosuch\n";
        assert_eq!(codes_with(&[STORE], app), vec![("W308".to_owned(), 5)]);
    }

    /// The file with `oo::define` runs before the call: tclsh 8.6.18 / 9.0.4
    /// answer `h` and `n`, and refuse `nosuch`.
    #[test]
    fn a_class_made_here_is_extended_by_a_foreign_definition() {
        let made = "oo::class create X {method f args {}}\noo::class create C {\n  \
                    constructor {} {oo::objdefine [self] mixin X}\n  method k {} {}\n}\n";
        for (extension, call, reported) in [
            ("oo::define C {method h {} {}}\n", "h", false),
            ("oo::define C method h {} {}\n", "nosuch", true),
            ("oo::define X method n args {}\n", "n 1", false),
            ("oo::define X method n args {}\n", "nosuch", true),
            ("oo::define X method unknown {n args} {}\n", "n 1", false),
            (
                "proc ext {} {oo::define X method n args {}}\n",
                "n 1",
                false,
            ),
            // A file that makes its own `C` is another program.
            ("oo::class create C {method h {} {}}\n", "h", true),
        ] {
            let app = format!("{made}source lib.tcl\n[C new] {call}\n");
            let expected = if reported {
                vec![("W308".to_owned(), 7)]
            } else {
                Vec::new()
            };
            assert_eq!(codes_with(&[extension], &app), expected, "{extension}{app}");
        }
    }

    /// `h` takes no argument here and any number after the other file ran.
    #[test]
    fn a_method_that_a_foreign_definition_replaces_has_no_arity() {
        let app = "oo::class create C {method h {} {}}\nsource lib.tcl\nset o [C new]\n$o h 1\n";
        let replaced = "oo::define C method h args {}\n";
        assert_eq!(codes_with(&[replaced], app), vec![]);
        assert_eq!(codes_with(&[], app), vec![("E003".to_owned(), 4)]);
    }
}
