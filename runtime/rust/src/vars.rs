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

//! The variable resolver — the variable parallel of the command resolver.
//!
//! One classification + one link walk, modelled on `tclVar.c:TclLookupSimpleVar`
//! (`tmp/tcl9.0.4`) and `namespace-tree.md` §5.3. Given a name and the current
//! `(frame, namespace)` context, decide which table holds it and follow any
//! `global`/`variable`/`upvar` links to the concrete cell:
//!
//! A name is a **namespace variable** (per `TclLookupSimpleVar`) when it is
//! qualified (`::`-containing) **or** there is no active proc frame (the global
//! scope or a `namespace eval` body). Otherwise it is a **frame-local** (proc)
//! variable. So:
//!
//! 1. **Qualified** (`::a::b::x`) → namespace `::a::b` (absolute if `::`-led, else
//!    relative to the current ns), simple tail `x`. The namespace must exist
//!    (writes into a missing one raise *parent namespace doesn't exist*; reads
//!    just miss).
//! 2. **Unqualified, in a proc** → the current frame's local table.
//! 3. **Unqualified, at global / `namespace eval` scope** → the current
//!    namespace's var table (so `set x` and `set ::x` at top level are the
//!    *same* global).
//!
//! All storage releases through [`crate::frame::VarTable`]'s refcount discipline;
//! `global`/`variable`/`upvar` install [`Link`]s ([`make_variable`] /
//! [`make_upvar`]). The coordinator borrows both the frame stack and the
//! namespace tree (the two var-table owners) from the interp.

use std::rc::{Rc, Weak};

use tcl_runtime_api::{FrameLinkOrigin, VarId};
use tcl_syntax::naming::{is_qualified, split_element_ref_bytes};

use crate::frame::{ElementAlias, FrameStack, Link, LinkHold, Var, VarError, VarHome, VarTable};
use crate::namespace::{Namespaces, NsId, GLOBAL};
use crate::obj::{self, TclObj};

/// Bound on the link walk so a pathological alias cycle can't spin forever
/// (matches the frame model's conservative guard; a real recursion limit lands
/// with the proc chunk).
const LINK_LIMIT: usize = 1000;

/// A concrete place a name resolves to: a table ([`VarHome`]) + simple name +
/// optional array element. Never itself a link.
struct Place {
    home: VarHome,
    name: Vec<u8>,
    elem: Option<Vec<u8>>,
}

/// The outcome of classifying + walking a name.
enum Resolved {
    /// A concrete place to read/write.
    Place(Place),
    /// A qualified name whose namespace does not exist. Writes raise
    /// `parent namespace doesn't exist`; reads/unsets treat it as not-found.
    NoNamespace,
    /// An alias still holds an element of an array that has been deleted.
    DetachedElement,
}

struct LinkedPlace<'a> {
    place: Place,
    alias: Option<&'a Rc<ElementAlias>>,
}

impl LinkedPlace<'_> {
    fn into_resolved(self) -> Resolved {
        if self.alias.is_some_and(|alias| alias.is_detached()) {
            Resolved::DetachedElement
        } else {
            Resolved::Place(self.place)
        }
    }
}

/// One resolved standalone variable binding selected by stable identity.
///
/// The table slot is deliberately not the identity: compiled slots survive an
/// ordinary `unset`, while a later recreation receives a new identity. During
/// an operation on this exact binding Tcl retains the `Var` cell, however, so
/// an unset-and-recreate inside one callback refills the retained identity.
/// `array get` holds this record across callbacks and compares `id` before
/// observing the table again.
#[derive(Clone, Debug)]
pub(crate) struct ArrayCellTarget {
    home: VarHome,
    name: Vec<u8>,
    id: VarId,
}

impl ArrayCellTarget {
    pub(crate) const fn id(&self) -> VarId {
        self.id
    }
}

/// The var home where the current context's *local* (unqualified, non-`::`)
/// names live, and where `global`/`variable`/`upvar` install their links. In a
/// proc that is the frame's table; at global / namespace-eval scope it is the
/// current namespace's table (the global frame and global ns share one table).
pub(crate) fn current_home(frames: &FrameStack, current_ns: NsId) -> VarHome {
    if frames.in_proc() {
        VarHome::Frame(frames.current_level())
    } else {
        VarHome::Namespace(current_ns)
    }
}

/// The table for `home` (read), or `None` if the level/ns is gone.
fn table<'a>(frames: &'a FrameStack, ns: &'a Namespaces, home: VarHome) -> Option<&'a VarTable> {
    match home {
        VarHome::Frame(level) => frames.table(level),
        VarHome::Namespace(id) => Some(ns.var_table(id)),
    }
}

/// The table for `home` (mutable). The caller has already proven `home` exists.
fn table_mut<'a>(
    frames: &'a mut FrameStack,
    ns: &'a mut Namespaces,
    home: VarHome,
) -> &'a mut VarTable {
    match home {
        VarHome::Frame(level) => frames.table_mut(level).expect("frame level exists"),
        VarHome::Namespace(id) => ns.var_table_mut(id),
    }
}

/// Classify `name` to its starting `(home, simple-name)`, or `NoNamespace` if it
/// is qualified into a namespace that does not exist.
fn classify(frames: &FrameStack, ns: &Namespaces, current_ns: NsId, name: &[u8]) -> Resolved {
    let (home, key) = if is_qualified(name) {
        match qualified_home(ns, current_ns, name) {
            Some((id, simple)) => (VarHome::Namespace(id), simple),
            None => return Resolved::NoNamespace,
        }
    } else {
        let home = ns_scope_fallback(ns, current_home(frames, current_ns), name);
        (home, name.to_vec())
    };
    Resolved::Place(Place {
        home,
        name: key,
        elem: None,
    })
}

/// The Tcl 8.x namespace-scope fallback.  An unqualified name whose home
/// is a non-global namespace with **no such variable** — a `variable`
/// declaration and an alias's undefined target both count as one, so neither
/// falls through — resolves to the GLOBAL namespace when it holds one, for
/// reads and writes alike; under
/// the default 9.0 semantics (TIP 278) the home is returned unchanged.
/// tclsh 8.6/9.0-pinned in `cross_version_vars_e2e.rs` (tcl-vm) and the unit
/// pairs below.
fn ns_scope_fallback(ns: &Namespaces, home: VarHome, name: &[u8]) -> VarHome {
    if !ns.ns_var_global_fallback {
        return home;
    }
    let VarHome::Namespace(id) = home else {
        return home;
    };
    if id == crate::namespace::GLOBAL {
        return home;
    }
    if !ns.var_table(id).holds(name) && ns.var_table(crate::namespace::GLOBAL).holds(name) {
        return VarHome::Namespace(crate::namespace::GLOBAL);
    }
    home
}

/// The `(namespace, simple name)` a qualified name selects from `context`.
/// Tcl 8.x also tries a relative qualifier from the global namespace when the
/// context path holds no such variable, an alias's undefined target counting
/// as one (`ObjFindNamespaceVar`'s alternate path); creation still targets
/// the context path, which may be missing.
fn qualified_home(ns: &Namespaces, context: NsId, name: &[u8]) -> Option<(NsId, Vec<u8>)> {
    let holds = |home: &Option<(NsId, Vec<u8>)>| {
        home.as_ref()
            .is_some_and(|(id, simple)| ns.var_table(*id).holds(simple))
    };
    let primary = ns.var_home(context, name);
    if !ns.ns_var_global_fallback || name.starts_with(b"::") || holds(&primary) {
        return primary;
    }
    let alternate = ns.var_home(GLOBAL, name);
    if holds(&alternate) {
        alternate
    } else {
        primary
    }
}

/// Follow `global`/`variable`/`upvar` links from `place` to the concrete cell.
fn follow_links<'a>(
    frames: &'a FrameStack,
    ns: &'a Namespaces,
    mut place: Place,
) -> LinkedPlace<'a> {
    let mut alias = None;
    for _ in 0..LINK_LIMIT {
        let Some(table) = table(frames, ns, place.home) else {
            break;
        };
        let Some(Var::Link(link)) = table.cell(&place.name) else {
            break;
        };
        let link = link.clone();
        alias = alias.or_else(|| table.element_alias(&place.name));
        // A self-link is the declared-but-undefined marker — stop here; the
        // cell reads as missing.
        if link.home == place.home && link.name == place.name && link.elem.is_none() {
            break;
        }
        // An element-on-element chain (`a(b)(c)`) is invalid; keep the outer
        // element and stop chaining elements (mirrors the frame model).
        let elem = match (place.elem.take(), link.elem) {
            (None, e) => e,
            (outer @ Some(_), _) => outer,
        };
        place = Place {
            home: link.home,
            name: link.name,
            elem,
        };
    }
    LinkedPlace { place, alias }
}

/// Whether installing `local` in the current context would make a namespace
/// variable point into a procedure frame. C rejects this inverted `upvar`
/// because the procedure cell can disappear before the namespace cell.
///
/// Follow an existing target link first: a proc-local `global`/`variable`
/// alias ultimately has namespace lifetime and is therefore safe.
pub(crate) fn upvar_would_invert(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    target: &Link,
    local: &[u8],
) -> bool {
    if !alias_is_namespace(frames, current_ns, local) {
        return false;
    }
    let target = follow_target(frames, ns, target);
    matches!(target.place.home, VarHome::Frame(level) if frames.is_proc_at(level))
}

/// Whether installing `local` in the current context would make a namespace
/// variable an alias of an element whose array is gone.
pub(crate) fn upvar_targets_orphan(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    target: &Link,
    local: &[u8],
) -> bool {
    target.elem.is_none()
        && alias_is_namespace(frames, current_ns, local)
        && follow_target(frames, ns, target)
            .alias
            .is_some_and(|alias| alias.is_detached())
}

fn alias_is_namespace(frames: &FrameStack, current_ns: NsId, local: &[u8]) -> bool {
    is_qualified(local) || matches!(current_home(frames, current_ns), VarHome::Namespace(_))
}

fn follow_target<'a>(frames: &'a FrameStack, ns: &'a Namespaces, target: &Link) -> LinkedPlace<'a> {
    follow_links(
        frames,
        ns,
        Place {
            home: target.home,
            name: target.name.clone(),
            elem: target.elem.clone(),
        },
    )
}

/// Classify then follow `global`/`variable`/`upvar` links to the concrete cell.
fn resolve(frames: &FrameStack, ns: &Namespaces, current_ns: NsId, name: &[u8]) -> Resolved {
    match classify(frames, ns, current_ns, name) {
        Resolved::Place(p) => follow_links(frames, ns, p).into_resolved(),
        other => other,
    }
}

/// Whether a store to `name` resolved from the current context lands in the
/// running procedure's own frame: a local of it, reached by name or through a
/// link that stays within it. A name at the global level, a qualified or
/// namespace name, and a local linked to a variable outside the frame all land
/// elsewhere.
pub(crate) fn lands_in_own_frame(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> bool {
    frames.in_proc()
        && matches!(
            resolve(frames, ns, current_ns, name),
            Resolved::Place(place) if place.home == VarHome::Frame(frames.current_level())
        )
}

/// [`lands_in_own_frame`] for a store resolved as if `level` were active: only
/// the running procedure's own level can be its frame.
pub(crate) fn lands_in_own_frame_at(
    frames: &FrameStack,
    ns: &Namespaces,
    name: &[u8],
    level: usize,
) -> bool {
    level == frames.current_level()
        && frames.is_proc_at(level)
        && matches!(
            resolve_at(frames, ns, name, level),
            Resolved::Place(place) if place.home == VarHome::Frame(level)
        )
}

/// The var home an unqualified name lives in when resolving against frame
/// `level` — the frame-addressed analogue of [`current_home`]: a proc frame's
/// own table, else that frame's namespace table (the global level → the global
/// namespace). Also the `Frames::link` target home (`state_traits.rs`).
pub(crate) fn home_at(frames: &FrameStack, level: usize) -> VarHome {
    if frames.is_proc_at(level) {
        VarHome::Frame(level)
    } else {
        VarHome::Namespace(frames.frame_ns(level))
    }
}

/// Frame-addressed [`classify`]: an unqualified name is a local of frame `level`
/// (or, for a non-proc frame, its namespace); a qualified name resolves in that
/// frame's namespace context.
fn classify_at(frames: &FrameStack, ns: &Namespaces, name: &[u8], level: usize) -> Resolved {
    let (home, key) = if is_qualified(name) {
        match qualified_home(ns, frames.frame_ns(level), name) {
            Some((id, simple)) => (VarHome::Namespace(id), simple),
            None => return Resolved::NoNamespace,
        }
    } else {
        let home = ns_scope_fallback(ns, home_at(frames, level), name);
        (home, name.to_vec())
    };
    Resolved::Place(Place {
        home,
        name: key,
        elem: None,
    })
}

/// Select the cell an `upvar` target names in the requested variable frame.
/// Keep the selected home and spelling so the existing link machinery
/// handles alias chains, lifetime checks and undefined targets.
pub(crate) fn upvar_target_at(
    frames: &FrameStack,
    ns: &Namespaces,
    spelling: &[u8],
    level: usize,
    current_ns: Option<NsId>,
) -> Option<Link> {
    let (base, elem) = split_element_ref_bytes(spelling)
        .map_or((spelling, None), |(base, elem)| (base, Some(elem.to_vec())));
    let selected = match current_ns {
        Some(current_ns) => classify(frames, ns, current_ns, base),
        None => classify_at(frames, ns, base, level),
    };
    let Resolved::Place(place) = selected else {
        return None;
    };
    Some(Link {
        home: place.home,
        name: place.name,
        elem,
    })
}

/// Frame-addressed [`resolve`]: classify `name` as if `level` were the active
/// frame (`FrameId`-addressed access), then follow links.
fn resolve_at(frames: &FrameStack, ns: &Namespaces, name: &[u8], level: usize) -> Resolved {
    match classify_at(frames, ns, name, level) {
        Resolved::Place(p) => follow_links(frames, ns, p).into_resolved(),
        other => other,
    }
}

/// Resolve an array-command spelling to the concrete variable binding it
/// currently reaches. The binding may be undefined or scalar; callers retain
/// it so a callback cannot steer the operation onto a replacement.
pub(crate) fn array_target_at(
    frames: &FrameStack,
    ns: &Namespaces,
    name: &[u8],
    level: usize,
) -> Option<ArrayCellTarget> {
    let Resolved::Place(place) = resolve_at(frames, ns, name, level) else {
        return None;
    };
    if place.elem.is_some() {
        return None;
    }
    let id = table(frames, ns, place.home)?.binding_id(&place.name)?;
    Some(ArrayCellTarget {
        home: place.home,
        name: place.name,
        id,
    })
}

/// Enumerate an exact binding only while it is still the array selected when
/// an operation began.
pub(crate) fn array_names_at_target(
    frames: &FrameStack,
    ns: &Namespaces,
    target: &ArrayCellTarget,
) -> Option<Vec<Vec<u8>>> {
    let table = table(frames, ns, target.home)?;
    if table.binding_id(&target.name) != Some(target.id) {
        return None;
    }
    table.array_names(&target.name)
}

pub(crate) fn with_array_state<T>(
    frames: &FrameStack,
    ns: &Namespaces,
    target: &ArrayCellTarget,
    operation: impl FnOnce(&tcl_cmd_core::array::search::ArrayState, &dyn Fn(&[u8]) -> bool) -> T,
) -> Option<T> {
    table(frames, ns, target.home)?.with_array_state(&target.name, target.id, operation)
}

pub(crate) fn array_target_is_set(
    frames: &FrameStack,
    ns: &Namespaces,
    target: &ArrayCellTarget,
) -> bool {
    let Some(table) = table(frames, ns, target.home) else {
        return false;
    };
    table.binding_id(&target.name) == Some(target.id) && table.is_set(&target.name)
}

pub(crate) fn retain_array_target(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    target: &ArrayCellTarget,
) -> bool {
    table_mut(frames, ns, target.home).retain_binding(&target.name, target.id)
}

pub(crate) fn release_array_target(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    target: &ArrayCellTarget,
) {
    table_mut(frames, ns, target.home).release_binding(&target.name, target.id);
}

/// Stable identities of the live array and element reached by a spelling just
/// before its read traces fire.
pub(crate) fn array_element_target_at(
    frames: &FrameStack,
    ns: &Namespaces,
    name: &[u8],
    key: &[u8],
    level: usize,
) -> Option<(ArrayCellTarget, VarId)> {
    let target = array_target_at(frames, ns, name, level)?;
    let element = table(frames, ns, target.home)?.element_id(&target.name, key)?;
    Some((target, element))
}

pub(crate) fn retain_array_element_target(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    target: &ArrayCellTarget,
    key: &[u8],
    element: VarId,
) -> bool {
    table_mut(frames, ns, target.home).retain_element(&target.name, key, element)
}

pub(crate) fn release_array_element_target(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    target: &ArrayCellTarget,
    key: &[u8],
    element: VarId,
) {
    table_mut(frames, ns, target.home).release_element(&target.name, key, element);
}

/// Read the exact element selected before a callback, returning `None` after
/// either the array or the element was unset and recreated under the same name.
pub(crate) fn get_element_at_target(
    frames: &FrameStack,
    ns: &Namespaces,
    target: &ArrayCellTarget,
    key: &[u8],
    element: VarId,
) -> Option<*mut TclObj> {
    table(frames, ns, target.home)?.load_elem_with_ids(&target.name, target.id, key, element)
}

/// The identity a variable trace on `name` belongs to, following
/// `global`/`variable`/`upvar` links to the concrete cell.
///
/// A trace must be keyed by the variable it resolves to, not by the spelling
/// used to register it: C Tcl hangs the trace off the `Var` struct
/// (`tclTrace.c`'s `TraceVarProc`), so `trace add variable ::v write …` fires
/// for a later `set v X` in the global namespace and — under the 8.x
/// namespace-scope fallback — for a `set v X` inside `namespace eval` that
/// reaches the same global. Reading the frame level and the element off the
/// resolved place is what extends that to an `upvar` alias, whose home
/// frame and array element the access spelling cannot show. Registration
/// and firing share this one `resolve` call, including the dialect-gated
/// fallback.
pub(crate) struct TraceHome {
    /// The home namespace, for a cell that lives in one.
    pub(crate) ns: Option<NsId>,
    /// The home call-frame level, for a proc-local cell.
    pub(crate) level: Option<usize>,
    /// The simple (unqualified) name the cell is filed under at its home.
    pub(crate) base: Vec<u8>,
    /// The array element the resolution ended on, when the access reached the
    /// cell through a link that names one (`upvar #0 a(k) e`). `None` for every
    /// direct access — an explicit `a(k)` spelling is split by the caller and
    /// never appears here.
    pub(crate) link_elem: Option<Vec<u8>>,
    pub(crate) detached: Option<Weak<ElementAlias>>,
}

pub(crate) fn trace_home(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> TraceHome {
    let Resolved::Place(place) = classify(frames, ns, current_ns, name) else {
        return TraceHome {
            ns: None,
            level: None,
            base: name.to_vec(),
            link_elem: None,
            detached: None,
        };
    };
    let resolved = follow_links(frames, ns, place);
    let (home_ns, level) = match resolved.place.home {
        VarHome::Namespace(id) => (Some(id), None),
        VarHome::Frame(level) => (None, Some(level)),
    };
    TraceHome {
        ns: home_ns,
        level,
        base: resolved.place.name,
        link_elem: resolved.place.elem,
        detached: resolved
            .alias
            .filter(|alias| alias.is_detached())
            .map(Rc::downgrade),
    }
}

/// Why a name may not become a link to a variable (`TclPtrObjMakeUpvarIdx`).
pub(crate) enum LinkConflict {
    /// It is the variable itself.
    Itself,
    /// It has traces.
    Traced,
    /// It is a variable already.
    Exists,
}

/// Whether `target` is an element of something that can't have elements: a
/// scalar, or an element itself.
pub(crate) fn element_of_non_array(frames: &FrameStack, ns: &Namespaces, target: &Link) -> bool {
    if target.elem.is_none() {
        return false;
    }
    let array = Place {
        home: target.home,
        name: target.name.clone(),
        elem: None,
    };
    let array = follow_links(frames, ns, array).place;
    array.elem.is_some()
        || table(frames, ns, array.home)
            .is_some_and(|table| table.is_set(&array.name) && !table.is_array(&array.name))
}

/// Why `local` at `home` may not be linked to `target`. `traced` tells whether
/// a variable at a home has traces of its own.
pub(crate) fn link_conflict(
    frames: &FrameStack,
    ns: &Namespaces,
    home: VarHome,
    local: &[u8],
    target: &Link,
    traced: impl FnOnce(VarHome, &[u8]) -> bool,
) -> Option<LinkConflict> {
    let place = Place {
        home: target.home,
        name: target.name.clone(),
        elem: target.elem.clone(),
    };
    let Place {
        home: at,
        name,
        elem,
    } = follow_links(frames, ns, place).place;
    if at == home && name == local && elem.is_none() {
        return Some(LinkConflict::Itself);
    }
    let table = table(frames, ns, home)?;
    match table.cell(local) {
        Some(Var::Link(link)) if (link.home, &link.name[..]) != (home, local) => None,
        _ if traced(home, local) => Some(LinkConflict::Traced),
        Some(Var::Scalar(_) | Var::Array(_)) => Some(LinkConflict::Exists),
        Some(Var::Link(_)) | None => None,
    }
}

/// The full name of the variable that the absolute name `written` leads to,
/// across links. It exists afterwards, unset if it is new.
///
/// # Errors
///
/// Why there can be no such variable.
pub(crate) fn object_variable_name(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    written: &[u8],
    links_to_elements: bool,
) -> Result<Vec<u8>, &'static str> {
    let (base, key) = crate::frame::split_array_ref(written);
    let (home, name) = ns
        .var_home(crate::namespace::GLOBAL, &base)
        .ok_or("parent namespace doesn't exist")?;
    let place = Place {
        home: VarHome::Namespace(home),
        name,
        elem: None,
    };
    let Place { home, name, elem } = follow_links(frames, ns, place).place;
    let full = |ns: &Namespaces, elem: Option<&[u8]>| {
        let mut full = match home {
            VarHome::Namespace(id) => ns.qualified_name(id),
            VarHome::Frame(_) => Vec::new(),
        };
        if !full.is_empty() && full != b"::" {
            full.extend_from_slice(b"::");
        }
        full.extend_from_slice(&name);
        if let Some(elem) = elem {
            full.push(b'(');
            full.extend_from_slice(elem);
            full.push(b')');
        }
        full
    };
    match (key, elem) {
        (Some(_), Some(_)) => Err("variable isn't array"),
        (Some(key), None) => {
            let table = table_mut(frames, ns, home);
            if table.is_set(&name) && !table.is_array(&name) {
                return Err("variable isn't array");
            }
            table
                .ensure_array(&name)
                .map_err(|_| "variable isn't array")?;
            Ok(full(ns, Some(&key)))
        }
        // Before 9.0 a link to an element reports the link.
        (None, Some(_)) if !links_to_elements => Ok(base),
        (None, Some(elem)) => Ok(full(ns, Some(&elem))),
        (None, None) => {
            table_mut(frames, ns, home).ensure_undefined(&name, home, false);
            Ok(full(ns, None))
        }
    }
}

// the public coordinator API (mirrors the old FrameStack surface)

/// `set name value` — write through links to wherever `name` resolves. The cell
/// takes a **+1** on `obj`. A qualified write into a missing namespace errors.
pub(crate) fn set(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
    obj: *mut TclObj,
) -> Result<(), VarError> {
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::DetachedElement),
    };
    let t = table_mut(frames, ns, place.home);
    match place.elem {
        Some(elem) => t.store_elem(&place.name, &elem, obj),
        None => t.store_scalar(&place.name, obj),
    }
}

/// `set name(key) value`. Errors if `name` is a scalar / its ns is missing.
pub(crate) fn set_elem(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
    key: &[u8],
    obj: *mut TclObj,
) -> Result<(), VarError> {
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::IsScalar),
    };
    if place.elem.is_some() {
        // `a(b)(c)` — the resolved place is already an element.
        return Err(VarError::IsScalar);
    }
    table_mut(frames, ns, place.home).store_elem(&place.name, key, obj)
}

/// `set name` — borrowed value, or `None` (unset / missing namespace).
pub(crate) fn get(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> Option<*mut TclObj> {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) => {
            let t = table(frames, ns, p.home)?;
            match &p.elem {
                Some(elem) => t.load_elem_or_default(&p.name, elem),
                None => t.load_scalar(&p.name),
            }
        }
        Resolved::NoNamespace | Resolved::DetachedElement => None,
    }
}

/// Look up a split name and keep the failure from the same storage lookup.
pub(crate) fn read_or_miss(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
    key: Option<&[u8]>,
) -> Result<*mut TclObj, tcl_cmd_core::VarMiss> {
    use tcl_cmd_core::VarMiss;

    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(place) => place,
        Resolved::NoNamespace => return Err(VarMiss::ParentNamespace),
        Resolved::DetachedElement if key.is_some() => return Err(VarMiss::NotArray),
        Resolved::DetachedElement => return Err(VarMiss::Undefined),
    };
    let vars = table(frames, ns, place.home).ok_or(VarMiss::NoSuchVariable)?;
    if place.elem.is_some() && key.is_some() {
        return Err(VarMiss::NotArray);
    }
    let result = vars.read_or_miss(&place.name, key.or(place.elem.as_deref()));
    if let (Err(_), Some(key)) = (&result, key.or(place.elem.as_deref())) {
        vars.look_up_absent_element(&place.name, key);
    }
    result.or_else(|miss| match (key, place.elem) {
        (Some(_), _) => vars.array_default(&place.name).ok_or(miss),
        (None, Some(_)) => vars.array_default(&place.name).ok_or(VarMiss::Undefined),
        (None, None) => Err(miss),
    })
}

// frame-addressed access (the `VarStore` `FrameId`-honouring path)
//
// These resolve `name` as if `level` were the active frame, following links —
// the `set`/`get`/`unset`/`exists` above are exactly these at the active level.
// The runtime's `VarStore` uses them only for a non-active `FrameId`; the active
// frame keeps the by-name accessors verbatim.

/// Frame-addressed [`get`] — read `name` resolved against frame `level`.
pub(crate) fn get_at(
    frames: &FrameStack,
    ns: &Namespaces,
    name: &[u8],
    level: usize,
) -> Option<*mut TclObj> {
    match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) => {
            let t = table(frames, ns, p.home)?;
            match &p.elem {
                Some(elem) => t.load_elem_or_default(&p.name, elem),
                None => t.load_scalar(&p.name),
            }
        }
        Resolved::NoNamespace | Resolved::DetachedElement => None,
    }
}

/// Frame-addressed array-element read. `name` and `key` stay separate so an
/// array base containing `(` is never reconstructed and parsed again.
pub(crate) fn get_elem_at(
    frames: &FrameStack,
    ns: &Namespaces,
    name: &[u8],
    key: &[u8],
    level: usize,
) -> Option<*mut TclObj> {
    match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home)?.load_elem_or_default(&p.name, key)
        }
        _ => None,
    }
}

/// Frame-addressed [`set`] — the cell takes a **+1** on `obj`.
pub(crate) fn set_at(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    name: &[u8],
    obj: *mut TclObj,
    level: usize,
) -> Result<(), VarError> {
    let place = match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::DetachedElement),
    };
    let t = table_mut(frames, ns, place.home);
    match place.elem {
        Some(elem) => t.store_elem(&place.name, &elem, obj),
        None => t.store_scalar(&place.name, obj),
    }
}

/// Frame-addressed array-element write. The caller retains ownership on an
/// error, matching [`set_at`].
pub(crate) fn set_elem_at(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    name: &[u8],
    key: &[u8],
    obj: *mut TclObj,
    level: usize,
) -> Result<(), VarError> {
    let place = match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) if p.elem.is_none() => p,
        Resolved::Place(_) => return Err(VarError::IsScalar),
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::IsScalar),
    };
    table_mut(frames, ns, place.home).store_elem(&place.name, key, obj)
}

/// Frame-addressed [`unset`] — returns whether the variable existed.
pub(crate) fn unset_at(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    name: &[u8],
    level: usize,
    recover_linked_array: bool,
) -> bool {
    let place = match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) => p,
        Resolved::NoNamespace | Resolved::DetachedElement => return false,
    };
    let t = table_mut(frames, ns, place.home);
    match place.elem {
        Some(elem) => t
            .remove_elem(&place.name, &elem, recover_linked_array)
            .is_ok(),
        None => t.remove(&place.name),
    }
}

/// Frame-addressed array-element removal. `name` and `key` remain a pair at
/// the storage boundary for the same reason as [`get_elem_at`].
pub(crate) fn unset_elem_at(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    name: &[u8],
    key: &[u8],
    level: usize,
) -> bool {
    match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) if p.elem.is_none() => table_mut(frames, ns, p.home)
            .remove_elem(&p.name, key, true)
            .is_ok(),
        _ => false,
    }
}

/// Frame-addressed [`exists`].
pub(crate) fn exists_at(frames: &FrameStack, ns: &Namespaces, name: &[u8], level: usize) -> bool {
    match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home).is_some_and(|t| t.is_set(&p.name))
        }
        Resolved::Place(p) => table(frames, ns, p.home)
            .and_then(|t| p.elem.as_ref().map(|e| t.load_elem(&p.name, e).is_some()))
            .unwrap_or(false),
        Resolved::NoNamespace | Resolved::DetachedElement => false,
    }
}

/// `set name(key)` — borrowed.
pub(crate) fn get_elem(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
    key: &[u8],
) -> Option<*mut TclObj> {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home)?.load_elem_or_default(&p.name, key)
        }
        _ => None,
    }
}

/// `array default set arrayName value` — ensure the array exists and set its
/// default value. `Err(IsScalar)` if the name is a non-array scalar.
pub(crate) fn set_array_default(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
    obj: *mut TclObj,
) -> Result<(), VarError> {
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::DetachedElement),
        _ => return Err(VarError::IsScalar),
    };
    let t = table_mut(frames, ns, place.home);
    t.ensure_array(&place.name)?;
    t.set_array_default(&place.name, obj);
    Ok(())
}

/// Whether the namespace a variable of this name would live in exists.
pub(crate) fn parent_namespace_exists(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> bool {
    !matches!(resolve(frames, ns, current_ns, name), Resolved::NoNamespace)
}

/// Ensure `name` is an (possibly empty) array, creating an empty one if it is
/// unset — `array set name {}` with an empty value list still materialises the
/// array (C's `TclArraySet`). A scalar `name` errors `IsScalar`. Resolves
/// links/namespaces like the element setters.
pub(crate) fn ensure_array(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> Result<(), VarError> {
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::DetachedElement),
        _ => return Err(VarError::IsScalar),
    };
    table_mut(frames, ns, place.home).ensure_array(&place.name)
}

pub(crate) fn ensure_traced_array_element(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
    key: &[u8],
) -> Result<(), VarError> {
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Ok(()),
    };
    let table = table_mut(frames, ns, place.home);
    if let Some(element) = place.elem {
        if table.is_array(&place.name) {
            return table.ensure_traced_element(&place.name, &element);
        }
        return Ok(());
    }
    table.ensure_traced_element(&place.name, key)
}

pub(crate) fn discard_trace_binding(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
) {
    let (base, element) = crate::frame::split_array_ref(name);
    let Resolved::Place(place) = resolve(frames, ns, current_ns, &base) else {
        return;
    };
    let table = table_mut(frames, ns, place.home);
    if let Some(key) = element.or(place.elem) {
        table.discard_traced_element(&place.name, &key);
    } else {
        table.discard_trace_marker(&place.name);
    }
}

/// Materialise an unset scalar cell for `trace add variable`.  This uses the
/// same self-link representation as `variable`: it is observable by traces,
/// but remains unset until a subsequent write.  A qualified name in a missing
/// namespace is an error, as it is for a normal variable write.
pub(crate) fn ensure_undefined(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> Result<(), VarError> {
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => p,
        Resolved::NoNamespace => return Err(VarError::NoSuchNamespace),
        Resolved::DetachedElement => return Err(VarError::DetachedElement),
        _ => return Err(VarError::IsScalar),
    };
    table_mut(frames, ns, place.home).ensure_undefined(&place.name, place.home, true);
    Ok(())
}

/// `array default get/exists` — the array's default value (following links), or
/// `None` if the name isn't an array or has no default.
pub(crate) fn array_default(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> Option<*mut TclObj> {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => table(frames, ns, p.home)?.array_default(&p.name),
        _ => None,
    }
}

/// `array default unset` — drop the array's default value (if any).
pub(crate) fn unset_array_default(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
) {
    if let Resolved::Place(p) = resolve(frames, ns, current_ns, name) {
        if p.elem.is_none() {
            table_mut(frames, ns, p.home).unset_array_default(&p.name);
        }
    }
}

/// `unset name` — remove the variable `name` resolves to (following links).
/// Returns whether it existed.
pub(crate) fn unset(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
    recover_linked_array: bool,
) -> Result<(), tcl_cmd_core::VarMiss> {
    use tcl_cmd_core::VarMiss;
    let place = match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) => p,
        Resolved::NoNamespace => return Err(VarMiss::NoSuchVariable),
        Resolved::DetachedElement => return Err(VarMiss::Undefined),
    };
    let t = table_mut(frames, ns, place.home);
    match place.elem {
        Some(elem) => t.remove_elem(&place.name, &elem, recover_linked_array),
        None if t.remove(&place.name) => Ok(()),
        None => Err(VarMiss::NoSuchVariable),
    }
}

/// Remove one explicitly named array element and preserve Tcl's failure stage.
pub(crate) fn unset_elem(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
    key: &[u8],
) -> Result<(), tcl_cmd_core::VarMiss> {
    use tcl_cmd_core::var::{classify_miss, VarShape};
    use tcl_cmd_core::VarOp;
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => {
            table_mut(frames, ns, p.home).remove_elem(&p.name, key, true)
        }
        Resolved::NoNamespace => Err(classify_miss(VarOp::Unset, VarShape::Missing, Some(false))),
        Resolved::Place(_) | Resolved::DetachedElement => {
            Err(classify_miss(VarOp::Unset, VarShape::Scalar, Some(false)))
        }
    }
}

pub(crate) fn physical_array_names(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> Option<Vec<Vec<u8>>> {
    let Resolved::Place(p) = resolve(frames, ns, current_ns, name) else {
        return None;
    };
    if p.elem.is_some() {
        return None;
    }
    table(frames, ns, p.home)?.physical_array_names(&p.name)
}

/// Flag the scalar `name` (following links to its home) `const` — the `const`
/// command, after the value has been stored.
pub(crate) fn mark_constant(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    name: &[u8],
) {
    if let Resolved::Place(p) = resolve(frames, ns, current_ns, name) {
        if p.elem.is_none() {
            table_mut(frames, ns, p.home).mark_constant(&p.name);
        }
    }
}

/// Whether `name` (following links) resolves to a `const` scalar.
pub(crate) fn is_constant(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> bool {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home).is_some_and(|t| t.is_constant(&p.name))
        }
        _ => false,
    }
}

/// Frame-addressed [`is_constant`]: resolve `name` as if `level` were active.
pub(crate) fn is_constant_at(
    frames: &FrameStack,
    ns: &Namespaces,
    name: &[u8],
    level: usize,
) -> bool {
    match resolve_at(frames, ns, name, level) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home).is_some_and(|t| t.is_constant(&p.name))
        }
        _ => false,
    }
}

/// `info consts` candidates in the active frame: direct constant cells plus
/// automatic `TclOO` instance projections whose resolved namespace target is
/// constant. Ordinary `global`/`upvar`/`variable` aliases are excluded.
pub(crate) fn const_names(frames: &FrameStack, ns: &Namespaces) -> Vec<Vec<u8>> {
    let mut names = frames.const_names();
    for (name, link) in frames.tcloo_instance_links() {
        if link.elem.is_none()
            && table(frames, ns, link.home).is_some_and(|table| table.is_constant(&link.name))
        {
            names.push(name);
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Whether `name` resolves to an array variable (the `set a` array-vs-scalar
/// diagnostic; `array exists`).
pub(crate) fn is_array(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> bool {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home).is_some_and(|t| t.is_array(&p.name))
        }
        _ => false,
    }
}

/// Whether the scalar/array `name` is set (`info exists`, scalar form).
pub(crate) fn exists(frames: &FrameStack, ns: &Namespaces, current_ns: NsId, name: &[u8]) -> bool {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => {
            table(frames, ns, p.home).is_some_and(|t| t.is_set(&p.name))
        }
        // A link resolved to an element, or a missing namespace: fall back to the
        // element check / not-found.
        Resolved::Place(p) => table(frames, ns, p.home)
            .and_then(|t| p.elem.as_ref().map(|e| t.load_elem(&p.name, e).is_some()))
            .unwrap_or(false),
        Resolved::NoNamespace | Resolved::DetachedElement => false,
    }
}

/// Whether the array element `name(key)` is set (`info exists arr(key)`).
pub(crate) fn exists_elem(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
    key: &[u8],
) -> bool {
    // `info exists arr(k)` checks the *actual* element — an array default does
    // not make a missing element "exist" (TIP 508).
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => table(frames, ns, p.home).is_some_and(|t| {
            let exists = t.load_elem(&p.name, key).is_some();
            if !exists {
                t.look_up_absent_element(&p.name, key);
            }
            exists
        }),
        _ => false,
    }
}

/// The element names of array `name` (`array names`/`array get`), or `None` if
/// `name` isn't an array, in its hash table's order.
pub(crate) fn array_names(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
) -> Option<Vec<Vec<u8>>> {
    match resolve(frames, ns, current_ns, name) {
        Resolved::Place(p) if p.elem.is_none() => table(frames, ns, p.home)?.array_names(&p.name),
        _ => None,
    }
}

/// Resolve a variable reference to its string bytes (the `$var`/`$arr(idx)`
/// subst hook). `None` for an unset/missing variable.
pub(crate) fn resolve_var_bytes(
    frames: &FrameStack,
    ns: &Namespaces,
    current_ns: NsId,
    name: &[u8],
    index: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let obj = match index {
        Some(key) => get_elem(frames, ns, current_ns, name, key)?,
        None => get(frames, ns, current_ns, name)?,
    };
    Some(obj::bytes_of(obj))
}

// link installation (global / variable / upvar)

/// Whether a link called otherwise may reach the namespace variable at `home`
/// or one of its elements. A suspended coroutine's links are out of sight, so
/// this compares the number of links with those found under the plain name.
pub(crate) fn links_rename(frames: &FrameStack, ns: &Namespaces, home: &TraceHome) -> bool {
    let Some(id) = home.ns else {
        return false;
    };
    let levels = (0..).map_while(|level| frames.table(level));
    let plain = levels
        .chain(ns.var_tables())
        .filter(|table| table.links_plainly(VarHome::Namespace(id), &home.base))
        .count();
    ns.var_table(id).held_links(&home.base) > plain
}

/// Keep an alias's element entry alive in either type of variable table.
/// Scalar frame variables already have stable slots.
fn hold_target(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    target: &mut Link,
) -> Option<LinkHold> {
    let resolved = follow_links(
        frames,
        ns,
        Place {
            home: target.home,
            name: target.name.clone(),
            elem: target.elem.clone(),
        },
    );
    if let Some(key) = resolved.place.elem {
        let home = resolved.place.home;
        let name = resolved.place.name;
        let hold = if let Some(alias) = resolved.alias {
            Some(LinkHold::Element {
                token: Rc::clone(alias),
            })
        } else {
            table_mut(frames, ns, home).hold_element(&name, &key)
        };
        if hold.is_some() {
            *target = Link {
                home,
                name,
                elem: Some(key),
            };
        }
        return hold;
    }
    target.home = resolved.place.home;
    target.name = resolved.place.name;
    match target.home {
        VarHome::Namespace(id) => Some(ns.var_table_mut(id).hold(&target.name)),
        VarHome::Frame(_) => None,
    }
}

/// `variable tail` / `global tail` — link the current context's `tail` to the
/// namespace var `target_ns::tail` (a no-op when the current context already *is*
/// `target_ns`). `global` is just this with `target_ns` resolved in the global
/// context (`::a::x` → `::a`, bare `x` → `::`).
pub(crate) fn make_variable(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    target_ns: NsId,
    tail: &[u8],
) {
    make_variable_mapped(frames, ns, current_ns, target_ns, tail, tail);
}

/// Like [`make_variable`] but links the local name `local` to a differently-
/// named namespace variable `target` in `target_ns` (TIP 500 private instance
/// variables, whose storage name is mangled per declaring class).
pub(crate) fn make_variable_mapped(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    target_ns: NsId,
    local: &[u8],
    target: &[u8],
) {
    make_variable_mapped_with_origin(
        frames,
        ns,
        current_ns,
        target_ns,
        local,
        target,
        FrameLinkOrigin::Ordinary,
    );
}

/// Install one automatic `TclOO` instance-variable projection.
pub(crate) fn make_tcloo_variable_mapped(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    target_ns: NsId,
    local: &[u8],
    target: &[u8],
) {
    make_variable_mapped_with_origin(
        frames,
        ns,
        current_ns,
        target_ns,
        local,
        target,
        FrameLinkOrigin::TclOoInstance,
    );
}

fn make_variable_mapped_with_origin(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    target_ns: NsId,
    local: &[u8],
    target: &[u8],
    origin: FrameLinkOrigin,
) {
    // A declaration materialises the namespace variable before it has a
    // value. On Tcl 8.x this also blocks the global alternate lookup.
    let target_home = VarHome::Namespace(target_ns);
    ns.var_table_mut(target_ns)
        .ensure_undefined(target, target_home, false);
    let here = current_home(frames, current_ns);
    if target_home == here && target == local {
        return;
    }
    let mut link = Link {
        home: target_home,
        name: target.to_vec(),
        elem: None,
    };
    let hold = if origin == FrameLinkOrigin::TclOoInstance {
        // The instance projection names the object namespace's direct cell.
        // `info consts` must distinguish that cell from an ordinary upvar.
        Some(ns.var_table_mut(target_ns).hold(target))
    } else {
        hold_target(frames, ns, &mut link)
    };
    table_mut(frames, ns, here).insert_link_with_origin(local, link, origin, hold);
}

/// Install an upvar in the local context. False means the destination is the
/// target cell itself.
pub(crate) fn make_upvar(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    current_ns: NsId,
    target: Link,
    local: &[u8],
) -> bool {
    let home = current_home(frames, current_ns);
    install_upvar(frames, ns, home, local, target)
}

/// Install an upvar as a variable in a specified namespace.
pub(crate) fn make_upvar_in(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    home_ns: NsId,
    tail: &[u8],
    target: Link,
) -> bool {
    install_upvar(frames, ns, VarHome::Namespace(home_ns), tail, target)
}

fn install_upvar(
    frames: &mut FrameStack,
    ns: &mut Namespaces,
    home: VarHome,
    local: &[u8],
    mut target: Link,
) -> bool {
    let resolved = follow_links(
        frames,
        ns,
        Place {
            home: target.home,
            name: target.name.clone(),
            elem: target.elem.clone(),
        },
    )
    .place;
    if resolved.home == home && resolved.name == local && resolved.elem.is_none() {
        table_mut(frames, ns, home).ensure_undefined(local, home, true);
        return false;
    }
    if target.home == home && target.name == local && target.elem.is_none() {
        return true;
    }
    let hold = hold_target(frames, ns, &mut target);
    table_mut(frames, ns, home).insert_link_with_origin(
        local,
        target,
        FrameLinkOrigin::Ordinary,
        hold,
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capi::Tcl_NewStringObj;
    use crate::counters;

    fn sobj(s: &[u8]) -> *mut TclObj {
        // fresh_zero string obj; the table takes the owning +1
        unsafe { Tcl_NewStringObj(s.as_ptr() as *const std::ffi::c_char, s.len() as isize) }
    }

    fn as_str(p: Option<*mut TclObj>) -> Option<Vec<u8>> {
        p.map(|obj| unsafe {
            let mut len: obj::TclSize = 0;
            let s = obj::get_string(obj, &mut len);
            std::slice::from_raw_parts(s as *const u8, len as usize).to_vec()
        })
    }

    /// Run `body` against a fresh `(frames, namespaces)` pair, then assert zero
    /// residual once both are dropped — the leak gate.
    fn leak_free(body: impl FnOnce(&mut FrameStack, &mut Namespaces)) {
        counters::reset();
        {
            let mut frames = FrameStack::new();
            let mut ns = Namespaces::new();
            body(&mut frames, &mut ns);
        }
        assert_eq!(
            counters::finalize(),
            0,
            "residual: {} objs, {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
    }

    #[test]
    fn global_scalar_set_get_unset() {
        leak_free(|f, ns| {
            set(f, ns, GLOBAL, b"x", sobj(b"hello")).unwrap();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"x")), Some(b"hello".to_vec()));
            set(f, ns, GLOBAL, b"x", sobj(b"world")).unwrap(); // overwrite releases
            assert_eq!(as_str(get(f, ns, GLOBAL, b"x")), Some(b"world".to_vec()));
            assert!(get(f, ns, GLOBAL, b"x").is_some());
            assert!(unset(f, ns, GLOBAL, b"x", false).is_ok());
            assert_eq!(get(f, ns, GLOBAL, b"x"), None);
        });
    }

    #[test]
    fn plain_and_global_qualified_alias_the_same_var() {
        // The headline fix: `::x` and `x` at global scope are one variable.
        leak_free(|f, ns| {
            set(f, ns, GLOBAL, b"pinged", sobj(b"1")).unwrap();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"::pinged")), Some(b"1".to_vec()));
            set(f, ns, GLOBAL, b"::pinged", sobj(b"2")).unwrap();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"pinged")), Some(b"2".to_vec()));
            let _ = unset(f, ns, GLOBAL, b"pinged", false);
        });
    }

    #[test]
    fn qualified_set_into_existing_namespace() {
        leak_free(|f, ns| {
            let a = ns.ensure_namespace(GLOBAL, b"::a");
            set(f, ns, GLOBAL, b"::a::x", sobj(b"5")).unwrap();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"::a::x")), Some(b"5".to_vec()));
            // and it reads as the unqualified `x` *inside* ::a.
            assert_eq!(as_str(get(f, ns, a, b"x")), Some(b"5".to_vec()));
            let _ = unset(f, ns, GLOBAL, b"::a::x", false);
        });
    }

    #[test]
    fn qualified_set_into_missing_namespace_errors() {
        leak_free(|f, ns| {
            // On the error path `set` does not take ownership, so the caller still
            // owns the fresh obj and must free it (the borrowed-on-error contract).
            let rejected = sobj(b"1");
            unsafe { obj::incr_ref_count(rejected) }; // caller owns +1
            assert_eq!(
                set(f, ns, GLOBAL, b"::nosuch::x", rejected),
                Err(VarError::NoSuchNamespace)
            );
            // The caller frees the rejected object because the failed set did
            // not retain it. A read of the same name simply misses.
            unsafe { obj::decr_ref_count(rejected) };
            assert_eq!(get(f, ns, GLOBAL, b"::nosuch::x"), None);
        });
    }

    #[test]
    fn qualified_array_element() {
        leak_free(|f, ns| {
            ns.ensure_namespace(GLOBAL, b"::a");
            set_elem(f, ns, GLOBAL, b"::a::arr", b"k", sobj(b"v")).unwrap();
            assert_eq!(
                as_str(get_elem(f, ns, GLOBAL, b"::a::arr", b"k")),
                Some(b"v".to_vec())
            );
            assert!(is_array(f, ns, GLOBAL, b"::a::arr"));
            let _ = unset(f, ns, GLOBAL, b"::a::arr", false);
        });
    }

    #[test]
    fn upvar_links_local_to_namespace_var() {
        leak_free(|f, ns| {
            let a = ns.ensure_namespace(GLOBAL, b"::a");
            set(f, ns, GLOBAL, b"::a::x", sobj(b"5")).unwrap();
            make_upvar(
                f,
                ns,
                GLOBAL,
                Link {
                    home: VarHome::Namespace(a),
                    name: b"x".to_vec(),
                    elem: None,
                },
                b"y",
            );
            assert_eq!(as_str(get(f, ns, GLOBAL, b"y")), Some(b"5".to_vec()));
            // write through the link updates the namespace var
            set(f, ns, GLOBAL, b"y", sobj(b"99")).unwrap();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"::a::x")), Some(b"99".to_vec()));
            // `unset y` follows the link and unsets the *target* (C Tcl); the link
            // cell remains but now points at an unset var.
            let _ = unset(f, ns, GLOBAL, b"y", false);
            assert_eq!(get(f, ns, GLOBAL, b"::a::x"), None);
            assert_eq!(get(f, ns, GLOBAL, b"y"), None);
            // the residual link cell owns nothing and is released on table drop.
        });
    }

    #[test]
    fn global_in_proc_links_to_global() {
        leak_free(|f, ns| {
            set(f, ns, GLOBAL, b"g", sobj(b"global-val")).unwrap();
            f.push(GLOBAL); // enter a proc frame
            assert_eq!(get(f, ns, GLOBAL, b"g"), None); // not visible without `global`
            make_variable(f, ns, GLOBAL, GLOBAL, b"g"); // `global g` == variable in :: context
            assert_eq!(
                as_str(get(f, ns, GLOBAL, b"g")),
                Some(b"global-val".to_vec())
            );
            set(f, ns, GLOBAL, b"g", sobj(b"updated")).unwrap(); // through the link
            f.pop();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"g")), Some(b"updated".to_vec()));
            let _ = unset(f, ns, GLOBAL, b"g", false);
        });
    }

    #[test]
    fn unqualified_in_proc_is_frame_local() {
        // Inside a proc, `set v` is a local — it does NOT touch the namespace var.
        leak_free(|f, ns| {
            let a = ns.ensure_namespace(GLOBAL, b"::a");
            set(f, ns, GLOBAL, b"::a::v", sobj(b"10")).unwrap();
            f.push(a);
            set(f, ns, a, b"v", sobj(b"99")).unwrap(); // current_ns = ::a, but in a proc
            assert_eq!(as_str(get(f, ns, a, b"v")), Some(b"99".to_vec())); // the local
            f.pop();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"::a::v")), Some(b"10".to_vec())); // untouched
            let _ = unset(f, ns, GLOBAL, b"::a::v", false);
        });
    }

    #[test]
    fn variable_in_proc_links_to_namespace_var() {
        leak_free(|f, ns| {
            let a = ns.ensure_namespace(GLOBAL, b"::a");
            f.push(a);
            make_variable(f, ns, a, a, b"v"); // `variable v` inside a proc of ::a
            set(f, ns, a, b"v", sobj(b"7")).unwrap(); // writes through to ::a::v
            f.pop();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"::a::v")), Some(b"7".to_vec()));
            let _ = unset(f, ns, GLOBAL, b"::a::v", false);
        });
    }

    #[test]
    fn global_at_top_level_is_a_noop() {
        // `global g` at global scope must not create a self-link (which would loop).
        leak_free(|f, ns| {
            make_variable(f, ns, GLOBAL, GLOBAL, b"g");
            assert_eq!(get(f, ns, GLOBAL, b"g"), None); // still unset, no link installed
            set(f, ns, GLOBAL, b"g", sobj(b"1")).unwrap();
            assert_eq!(as_str(get(f, ns, GLOBAL, b"g")), Some(b"1".to_vec()));
            let _ = unset(f, ns, GLOBAL, b"g", false);
        });
    }
}
