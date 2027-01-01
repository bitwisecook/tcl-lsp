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

//! Variable tables + call frames, extended for namespaces.
//!
//! Canonical model: `tclInt.h`'s `Var` is a tagged union
//! `{ scalar objPtr | array tablePtr | linkPtr }` held in a hash table
//! (`tmp/tcl9.0.4/generic/tclVar.c`). In C every variable lives in *some*
//! [`VarTable`]: a proc call frame's locals, or a **namespace** var table
//! (`Namespace.varTable`) — the global frame's table *is* the global
//! namespace's. This module owns the cell mechanics ([`Var`], [`VarTable`]) and
//! the call-frame container ([`FrameStack`]); the **classification + link walk**
//! that ties frames and namespaces together (the variable parallel of the
//! command resolver) lives in [`crate::vars`].
//!
//! Representation decisions (see namespace-tree.md §5.3):
//! - **`BTreeMap`** (not `HashMap`) for both the var table and array elements —
//!   deterministic iteration (`std::HashMap`'s `RandomState` would make
//!   `info vars` / `array names` vary run-to-run, poison for an oracle-diffed
//!   port) and zero external deps.
//! - **Links resolved by path** ([`Link`] = `{home, name, elem}`), not Tcl's
//!   direct `linkPtr`, so a target map reallocating can't dangle a pointer. The
//!   `home` ([`VarHome`]) is either a frame level or a namespace — `global` /
//!   `variable` / `upvar` all produce one shape. Element links retain the
//!   original array entry so another array at the same path cannot retarget them.
//! - **`VarTable` releases on `Drop`** (matches `TclFreeVar` and keeps every
//!   refcount move visible to the leak counters, `crate::counters`) — so a
//!   dropped frame *or* namespace never leaks, with no hand-written cleanup.
//!
//! Refcount discipline (`memory-management.md` MM-B, `refcount-contract.md`):
//! a scalar cell / array element owns **+1** of its object; storing retains,
//! overwriting/unsetting/dropping releases. Links own no object references.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};

use tcl_cmd_core::array::search::ArrayState;
use tcl_runtime_api::{FrameLinkOrigin, VarId};

use crate::namespace::NsId;
use crate::obj::{self, Owned, TclObj};

static NEXT_VAR_ID: AtomicU32 = AtomicU32::new(1);

fn fresh_var_id() -> VarId {
    let raw = NEXT_VAR_ID.fetch_add(1, Ordering::Relaxed);
    assert_ne!(raw, u32::MAX, "standalone variable identity exhausted");
    VarId(raw)
}

/// A variable cell: the `tclInt.h` `Var` union as an enum.
pub enum Var {
    /// A scalar — owns **+1** of the object.
    Scalar(*mut TclObj),
    /// An associative array: element key → value (each owns **+1**).
    Array(BTreeMap<Vec<u8>, *mut TclObj>),
    /// An `upvar`/`global`/`variable` alias to another variable (owns nothing).
    Link(Link),
}

/// Where a variable physically lives: a proc-call frame, or a namespace var
/// table. `upvar` produces `Frame`; `global`/`variable` produce `Namespace`.
/// The global frame and the global namespace share one table, so a level-0
/// frame target is canonicalised to `Namespace(GLOBAL)` at the link site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarHome {
    /// A proc call frame's local table, by absolute level.
    Frame(usize),
    /// A namespace's variable table, by arena id.
    Namespace(NsId),
}

/// A path-resolved alias target (an `upvar`/`global`/`variable` link).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Where the target variable lives.
    pub home: VarHome,
    /// Target variable name (simple, within `home`'s table).
    pub name: Vec<u8>,
    /// Target array element, for `upvar … a(b) x`.
    pub elem: Option<Vec<u8>>,
}

impl Var {
    /// Release every object reference this var owns. Consumes `self`; call
    /// exactly once when the cell leaves its table.
    fn release(self) {
        match self {
            // SAFETY: a stored cell owns a +1 on each object; releasing balances
            // the retain taken when it was stored.
            Var::Scalar(p) => unsafe { obj::decr_ref_count(p) },
            Var::Array(map) => {
                for (_, p) in map {
                    unsafe { obj::decr_ref_count(p) }
                }
            }
            Var::Link(_) => {}
        }
    }
}

/// Why a variable write failed (the type-mismatch / namespace cases Tcl reports).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarError {
    /// `set a v` where `a` is an array (`can't set "a": variable is array`).
    IsArray,
    /// `set a(k) v` where `a` is a scalar (`can't set "a(k)": variable isn't array`).
    IsScalar,
    /// `set ::nosuch::x v` — a qualified write whose namespace doesn't exist
    /// (`can't set "::nosuch::x": parent namespace doesn't exist`). Only the
    /// *create* path raises this; reads/unsets of the same name report
    /// `no such variable` instead.
    NoSuchNamespace,
    /// The alias's target was an element of a deleted array.
    DetachedElement,
    /// A write trace's callback errored: the set fails with `can't set "name":
    /// <msg>`, the trace message carried out-of-band in `TraceTable::pending_err`
    /// (kept unit so `VarError` stays `Copy`; the `var_error` callers propagate
    /// it unchanged).
    TraceError,
    /// A write/unset of a `const` variable (`can't set "name": variable is a
    /// constant`; the command supplies the `set`/`incr`/`unset` verb).
    IsConstant,
    /// A store that would land outside the running procedure's own frame while
    /// stores are confined (`can't set "name": stores are confined to the
    /// activation`; `Interp::confine_stores`).
    Confined,
}

// VarTable — the per-frame / per-namespace name→cell store + cell mechanics.

struct ElementBinding {
    id: VarId,
    traced: bool,
    operation_refs: usize,
    alias: Weak<ElementAlias>,
}

impl ElementBinding {
    fn new() -> Self {
        Self {
            id: fresh_var_id(),
            traced: false,
            operation_refs: 0,
            alias: Weak::new(),
        }
    }

    fn is_retained(&self) -> bool {
        self.traced || self.operation_refs != 0 || self.alias.strong_count() != 0
    }
}

type ReleasedAliases = RefCell<Vec<(Vec<u8>, VarId)>>;

pub(crate) struct ElementAlias {
    released: Weak<ReleasedAliases>,
    key: Vec<u8>,
    id: VarId,
}

impl ElementAlias {
    pub(crate) fn id(&self) -> VarId {
        self.id
    }

    pub(crate) fn is_detached(&self) -> bool {
        self.released.strong_count() == 0
    }
}

impl Drop for ElementAlias {
    fn drop(&mut self) {
        if let Some(released) = self.released.upgrade() {
            released
                .borrow_mut()
                .push((std::mem::take(&mut self.key), self.id));
        }
    }
}

pub(crate) enum LinkHold {
    Variable { _token: Rc<()> },
    Element { token: Rc<ElementAlias> },
}

#[derive(Default)]
struct ArrayBindings {
    elements: BTreeMap<Vec<u8>, ElementBinding>,
    state: ArrayState,
    released: Option<Rc<ReleasedAliases>>,
}

impl ArrayBindings {
    fn ensure_element(&mut self, key: &[u8]) -> &mut ElementBinding {
        self.elements.entry(key.to_vec()).or_insert_with(|| {
            self.state.insert(key);
            ElementBinding::new()
        })
    }

    fn hold_element(&mut self, key: &[u8]) -> LinkHold {
        let released = Rc::downgrade(self.released.get_or_insert_with(Rc::default));
        let binding = self.ensure_element(key);
        let token = binding.alias.upgrade().unwrap_or_else(|| {
            let token = Rc::new(ElementAlias {
                released,
                key: key.to_vec(),
                id: binding.id,
            });
            binding.alias = Rc::downgrade(&token);
            token
        });
        LinkHold::Element { token }
    }

    fn collect_undefined(&mut self, values: &BTreeMap<Vec<u8>, *mut TclObj>, key: &[u8]) {
        if !values.contains_key(key)
            && self
                .elements
                .get(key)
                .is_some_and(|entry| !entry.is_retained())
        {
            self.elements.remove(key);
            self.state.discard_undefined(key);
        }
    }

    /// Dropping an alias can happen while any frame or namespace is being
    /// destroyed. Drain its releases before observing or changing the table.
    fn collect_released(&mut self, values: &BTreeMap<Vec<u8>, *mut TclObj>) {
        let Some(released) = self.released.as_ref() else {
            return;
        };
        let released = std::mem::take(&mut *released.borrow_mut());
        for (key, id) in released {
            if self.elements.get(&key).is_some_and(|entry| entry.id == id) {
                self.collect_undefined(values, &key);
            }
        }
    }
}

/// One addressable cell of a [`VarTable`]: the name it is bound to and the
/// variable currently in it, if any.
///
/// `var` is `None` for a *reserved but undefined* cell — a compiled slot bound
/// before its first assignment, or a local that has been `unset`. Reserving
/// rather than removing is what makes a slot index stable: the next write of
/// that name refills this same cell, so an indexed and a named access can never
/// end up looking at two different variables.
struct Cell {
    name: Vec<u8>,
    var: Option<Var>,
    /// Identity of the currently bound variable. The slot survives `unset` for
    /// compiled access, while this token normally does not. An in-flight
    /// operation retains the exact Tcl `Var` cell, so recreation during that
    /// operation refills this identity instead of capturing an unrelated one.
    binding_id: Option<VarId>,
    /// In-flight array ensemble operations retaining this binding. A direct
    /// unset leaves the Tcl cell available for same-name recreation until the
    /// final operation releases it, while an ordinary unset starts a new
    /// binding immediately.
    operation_refs: usize,
    /// Physical entries, including undefined cells retained by traces or links.
    /// RefCell lets read-only array commands collect releases from dropped aliases.
    array: Option<Box<RefCell<ArrayBindings>>>,
    /// Flagged `const` (TIP 677): a write or unset errors with `variable is a
    /// constant`. On the cell rather than in a side set so a compiled slot's
    /// write check is the same O(1) index as the write itself.
    constant: bool,
    /// A trace created an undefined cell without declaring the variable.
    trace_only: bool,
    /// `variable`, or an object, declared the variable (C's `VAR_NAMESPACE_VAR`).
    declared: bool,
    /// Why a link occupies this frame cell. `TclOO`'s automatic instance
    /// projections participate in `info consts`; ordinary aliases do not.
    link_origin: FrameLinkOrigin,
    /// The live aliases naming this cell, as the strong count beyond this
    /// one: C's `Var.refCount`, which keeps an undefined target in its table
    /// while any `upvar` still names it.
    holders: Option<Rc<()>>,
    /// This cell's hold on its link target, released with the link.
    hold: Option<LinkHold>,
    /// **The per-cell trace bit**: whether a variable trace can observe this
    /// cell, together with the variable-trace epoch that answer was computed
    /// for.
    ///
    /// The answer itself is derived — resolving the cell's name the way trace
    /// firing does, so an `upvar` link reports its *target*'s traces and an
    /// array reports its elements' — and this caches it. Every add, remove,
    /// frame teardown, and unset that touches the trace set bumps the epoch
    /// through the interpreter's one `VariableTrace` invalidation chokepoint,
    /// so a stale entry is always *recomputed* rather than trusted. A bit
    /// maintained by hand at each of those sites could drift, and a wrong
    /// "untraced" is a silently missed trace.
    ///
    /// Epoch `0` is the never-computed sentinel; the interpreter's epoch starts
    /// at `1`.
    traced: core::cell::Cell<(u64, bool)>,
}

impl Cell {
    fn element_id(&self, key: &[u8]) -> Option<VarId> {
        self.array
            .as_ref()?
            .borrow()
            .elements
            .get(key)
            .map(|binding| binding.id)
    }

    fn is_bound(&self) -> bool {
        self.var.is_some()
            || self
                .holders
                .as_ref()
                .is_some_and(|token| Rc::strong_count(token) > 1)
    }
}

/// A variable table: simple-name → [`Var`] cell, with the refcount discipline
/// for the objects its scalars/arrays own. **Direct** ops only — no link
/// following (that crosses tables and is the [`crate::vars`] coordinator's job).
/// Used by both a call [`Frame`] and a namespace (`namespace.rs`).
///
/// Cells live in a slot-indexed array with an ordered name → slot side table.
/// Named access costs the same one ordered lookup it always did; a compiled
/// local that has resolved its slot once addresses the cell directly, which is
/// what makes `tcl_codegen_slot_get`/`slot_set` O(1) while `info vars`,
/// `upvar`, `trace`, and `unset` still reach that very cell by name.
#[derive(Default)]
pub struct VarTable {
    /// The cells, addressed by a stable slot index. A cell is never moved or
    /// dropped while the table lives, so a slot index stays valid.
    cells: Vec<Cell>,
    /// Simple name → slot. Ordered, so `info vars` / `array names` iterate
    /// deterministically (the reason this was a `BTreeMap` to begin with).
    slots: BTreeMap<Vec<u8>, usize>,
    /// Per-array default values (TIP 508 `array default set`): array name → the
    /// value returned for a read of a missing element. Each owns a **+1**.
    array_defaults: BTreeMap<Vec<u8>, *mut TclObj>,
}

impl VarTable {
    /// The slot `name` occupies, reserving an empty one if it has none yet.
    ///
    /// This is the compiled-local binding operation: after it, the slot and the
    /// name are two ways of addressing one cell, for the table's lifetime.
    pub(crate) fn slot_for(&mut self, name: &[u8]) -> usize {
        if let Some(slot) = self.slots.get(name) {
            return *slot;
        }
        let slot = self.cells.len();
        self.cells.push(Cell {
            name: name.to_vec(),
            var: None,
            binding_id: None,
            operation_refs: 0,
            array: None,
            constant: false,
            trace_only: false,
            declared: false,
            link_origin: FrameLinkOrigin::Ordinary,
            holders: None,
            hold: None,
            traced: core::cell::Cell::new((0, false)),
        });
        self.slots.insert(name.to_vec(), slot);
        slot
    }

    /// The variable in `slot`, or `None` when the slot is out of range or its
    /// cell is currently undefined.
    pub(crate) fn cell_at(&self, slot: usize) -> Option<&Var> {
        self.cells.get(slot)?.var.as_ref()
    }

    /// The name `slot` is bound to (an out-of-range slot has none).
    pub(crate) fn slot_name(&self, slot: usize) -> Option<&[u8]> {
        self.cells.get(slot).map(|cell| cell.name.as_slice())
    }

    /// `slot`'s cached trace answer, if it was computed for `epoch`.
    pub(crate) fn cached_trace_flag(&self, slot: usize, epoch: u64) -> Option<bool> {
        let (cached_epoch, traced) = self.cells.get(slot)?.traced.get();
        (cached_epoch == epoch).then_some(traced)
    }

    /// Record `slot`'s trace answer for `epoch`.
    pub(crate) fn set_cached_trace_flag(&self, slot: usize, epoch: u64, traced: bool) {
        if let Some(cell) = self.cells.get(slot) {
            cell.traced.set((epoch, traced));
        }
    }

    /// The cell bound to `name`, if the table has ever reserved one.
    fn get(&self, name: &[u8]) -> Option<&Var> {
        self.cells[*self.slots.get(name)?].var.as_ref()
    }

    fn get_mut(&mut self, name: &[u8]) -> Option<&mut Var> {
        let slot = *self.slots.get(name)?;
        self.cells[slot].var.as_mut()
    }

    /// Store `var` under `name`, returning the variable it displaced.
    fn put(&mut self, name: &[u8], var: Var) -> Option<Var> {
        let slot = self.slot_for(name);
        let cell = &mut self.cells[slot];
        cell.link_origin = FrameLinkOrigin::Ordinary;
        cell.trace_only = false;
        cell.hold = None;
        if cell.binding_id.is_none() {
            cell.binding_id = Some(fresh_var_id());
        }
        cell.array = if let Var::Array(elements) = &var {
            let mut array = Box::<RefCell<ArrayBindings>>::default();
            for key in elements.keys() {
                array.get_mut().ensure_element(key);
            }
            Some(array)
        } else {
            None
        };
        cell.var.replace(var)
    }

    /// Empty `name`'s cell, returning what it held. The cell and its slot stay
    /// reserved so a compiled slot keeps addressing the same variable.
    fn take(&mut self, name: &[u8]) -> Option<Var> {
        let slot = *self.slots.get(name)?;
        let cell = &mut self.cells[slot];
        if cell.operation_refs == 0 {
            cell.binding_id = None;
        }
        cell.hold = None;
        cell.trace_only = false;
        cell.declared = false;
        cell.array = None;
        cell.var.take()
    }

    /// Keep an undefined namespace variable in its lookup table while aliased.
    pub(crate) fn hold(&mut self, name: &[u8]) -> LinkHold {
        let slot = self.slot_for(name);
        let holders = &mut self.cells[slot].holders;
        LinkHold::Variable {
            _token: Rc::clone(holders.get_or_insert_with(Rc::default)),
        }
    }

    /// Attach an alias to an array element, creating its undefined cell if needed.
    pub(crate) fn hold_element(&mut self, name: &[u8], key: &[u8]) -> Option<LinkHold> {
        self.ensure_array(name).ok()?;
        let cell = &mut self.cells[self.slots[name]];
        let (Some(Var::Array(values)), Some(array)) = (&cell.var, &mut cell.array) else {
            return None;
        };
        let array = array.get_mut();
        array.collect_released(values);
        Some(array.hold_element(key))
    }

    pub(crate) fn element_alias(&self, name: &[u8]) -> Option<&Rc<ElementAlias>> {
        let cell = &self.cells[*self.slots.get(name)?];
        match cell.hold.as_ref()? {
            LinkHold::Element { token } => Some(token),
            LinkHold::Variable { .. } => None,
        }
    }

    /// Reserve an undefined cell for a declaration or trace. A declaration
    /// makes an existing trace-only cell visible to variable enumeration.
    pub(crate) fn ensure_undefined(&mut self, name: &[u8], home: VarHome, trace_only: bool) {
        let slot = self.slot_for(name);
        if self.cells[slot].var.is_none() {
            self.insert_link(
                name,
                Link {
                    home,
                    name: name.to_vec(),
                    elem: None,
                },
            );
            self.cells[slot].trace_only = trace_only;
        } else if !trace_only {
            self.cells[slot].trace_only = false;
        }
        self.cells[slot].declared |= !trace_only;
    }

    pub(crate) fn discard_trace_marker(&mut self, name: &[u8]) {
        if self
            .slots
            .get(name)
            .is_some_and(|slot| self.cells[*slot].trace_only)
        {
            let _ = self.take(name);
        }
    }

    /// Whether name lookup finds a variable at `name`: one that is defined or
    /// declared, or an undefined one an alias still holds.
    pub(crate) fn holds(&self, name: &[u8]) -> bool {
        self.slots
            .get(name)
            .is_some_and(|slot| self.cells[*slot].is_bound())
    }

    /// Whether `name` here is a link to the variable `name` of `home`.
    pub(crate) fn links_plainly(&self, home: VarHome, name: &[u8]) -> bool {
        self.slots.get(name).is_some_and(|slot| {
            let cell = &self.cells[*slot];
            cell.hold.is_some()
                && matches!(&cell.var, Some(Var::Link(link))
                    if link.home == home && link.name == name && link.elem.is_none())
        })
    }

    /// How many links name the variable `name` or one of its elements.
    pub(crate) fn held_links(&self, name: &[u8]) -> usize {
        let Some(slot) = self.slots.get(name) else {
            return 0;
        };
        let cell = &self.cells[*slot];
        let whole = cell.holders.as_ref().map_or(0, |h| Rc::strong_count(h) - 1);
        let elements = cell.array.as_ref().map_or(0, |array| {
            let array = array.borrow();
            let links = array.elements.values().map(|e| e.alias.strong_count());
            links.sum()
        });
        whole + elements
    }

    /// Identity of the variable currently bound at `name`.
    pub(crate) fn binding_id(&self, name: &[u8]) -> Option<VarId> {
        let slot = *self.slots.get(name)?;
        self.cells[slot].var.as_ref()?;
        self.cells[slot].binding_id
    }

    /// Retain the exact current binding for an array operation.
    pub(crate) fn retain_binding(&mut self, name: &[u8], id: VarId) -> bool {
        let Some(slot) = self.slots.get(name).copied() else {
            return false;
        };
        let cell = &mut self.cells[slot];
        if cell.binding_id != Some(id) {
            return false;
        }
        cell.operation_refs += 1;
        true
    }

    /// Release a retained array binding, discarding an undefined identity once
    /// no operation can still observe it.
    pub(crate) fn release_binding(&mut self, name: &[u8], id: VarId) {
        let Some(slot) = self.slots.get(name).copied() else {
            return;
        };
        let cell = &mut self.cells[slot];
        if cell.binding_id != Some(id) || cell.operation_refs == 0 {
            return;
        }
        cell.operation_refs -= 1;
        if cell.operation_refs == 0 && cell.var.is_none() {
            cell.binding_id = None;
        }
    }

    /// Identity of a defined element of the current array binding.
    pub(crate) fn element_id(&self, name: &[u8], key: &[u8]) -> Option<VarId> {
        let slot = *self.slots.get(name)?;
        let cell = &self.cells[slot];
        matches!(cell.var.as_ref(), Some(Var::Array(map)) if map.contains_key(key))
            .then(|| cell.element_id(key))
            .flatten()
    }

    pub(crate) fn retain_element(&mut self, name: &[u8], key: &[u8], id: VarId) -> bool {
        let Some(binding) = self.slots.get(name).and_then(|slot| {
            self.cells[*slot]
                .array
                .as_mut()?
                .get_mut()
                .elements
                .get_mut(key)
        }) else {
            return false;
        };
        if binding.id != id {
            return false;
        }
        binding.operation_refs += 1;
        true
    }

    pub(crate) fn release_element(&mut self, name: &[u8], key: &[u8], id: VarId) {
        let Some(slot) = self.slots.get(name).copied() else {
            return;
        };
        let cell = &mut self.cells[slot];
        let (Some(Var::Array(values)), Some(array)) = (&cell.var, &mut cell.array) else {
            return;
        };
        let array = array.get_mut();
        if let Some(binding) = array
            .elements
            .get_mut(key)
            .filter(|binding| binding.id == id && binding.operation_refs != 0)
        {
            binding.operation_refs -= 1;
            array.collect_undefined(values, key);
        }
    }

    /// Read an element only if both its array and element identities still
    /// match the cells selected before a trace callback.
    pub(crate) fn load_elem_with_ids(
        &self,
        name: &[u8],
        array: VarId,
        key: &[u8],
        element: VarId,
    ) -> Option<*mut TclObj> {
        let slot = *self.slots.get(name)?;
        let cell = &self.cells[slot];
        if cell.binding_id != Some(array) || cell.element_id(key) != Some(element) {
            return None;
        }
        match cell.var.as_ref()? {
            Var::Array(map) => map.get(key).copied(),
            Var::Scalar(_) | Var::Link(_) => None,
        }
    }

    /// Every defined variable, in name order.
    fn iter(&self) -> impl Iterator<Item = (&[u8], &Var)> {
        self.slots
            .iter()
            .filter_map(|(name, slot)| Some((name.as_slice(), self.cells[*slot].var.as_ref()?)))
    }
    /// The cell bound to `name`, if any (for link inspection / introspection).
    pub(crate) fn cell(&self, name: &[u8]) -> Option<&Var> {
        self.get(name)
    }

    /// Whether `name` is a `const` scalar here.
    pub(crate) fn is_constant(&self, name: &[u8]) -> bool {
        self.slots
            .get(name)
            .is_some_and(|slot| self.cells[*slot].constant)
    }

    /// Names of the `const` scalars in this table (`info consts`), sorted.
    pub(crate) fn const_names(&self) -> Vec<&[u8]> {
        self.slots
            .iter()
            .filter(|(_, slot)| self.cells[**slot].constant)
            .map(|(name, _)| name.as_slice())
            .collect()
    }

    /// Automatic `TclOO` instance links in this table. The variable coordinator
    /// resolves their targets because those may live in another table.
    pub(crate) fn tcloo_instance_links(&self) -> Vec<(&[u8], &Link)> {
        self.slots
            .iter()
            .filter_map(|(name, slot)| {
                let cell = &self.cells[*slot];
                if cell.link_origin != FrameLinkOrigin::TclOoInstance {
                    return None;
                }
                match cell.var.as_ref()? {
                    Var::Link(link) => Some((name.as_slice(), link)),
                    Var::Scalar(_) | Var::Array(_) => None,
                }
            })
            .collect()
    }

    /// Set array `name`'s default value (`array default set`), releasing any
    /// prior default. The table pins the value with **+2**: one for ownership,
    /// and one so a read of the default always sees it as *shared* — a
    /// read-modify-write (`lappend`/`append`/`dict`) then copies rather than
    /// mutating the stored default in place (TIP 508 copy-on-write).
    pub(crate) fn set_array_default(&mut self, name: &[u8], obj: *mut TclObj) {
        // SAFETY: retain the new default twice, release any prior one twice.
        unsafe {
            obj::incr_ref_count(obj);
            obj::incr_ref_count(obj);
        }
        if let Some(old) = self.array_defaults.insert(name.to_vec(), obj) {
            unsafe {
                obj::decr_ref_count(old);
                obj::decr_ref_count(old);
            }
        }
    }

    /// Array `name`'s default value, if one is set (`array default get`, and the
    /// fallback for a read of a missing element). Borrowed; the table keeps its +1.
    pub(crate) fn array_default(&self, name: &[u8]) -> Option<*mut TclObj> {
        self.array_defaults.get(name).copied()
    }

    /// Remove array `name`'s default value (`array default unset`).
    pub(crate) fn unset_array_default(&mut self, name: &[u8]) {
        if let Some(old) = self.array_defaults.remove(name) {
            // SAFETY: balances the +2 taken in `set_array_default`.
            unsafe {
                obj::decr_ref_count(old);
                obj::decr_ref_count(old);
            }
        }
    }

    /// Flag the scalar `name` `const` (the `const` command, after its value is
    /// stored). A no-op if already flagged.
    pub(crate) fn mark_constant(&mut self, name: &[u8]) {
        let slot = self.slot_for(name);
        self.cells[slot].constant = true;
    }

    /// `set name value` into this table directly. The cell takes a **+1**.
    pub(crate) fn store_scalar(&mut self, name: &[u8], obj: *mut TclObj) -> Result<(), VarError> {
        if self.is_constant(name) {
            return Err(VarError::IsConstant);
        }
        match self.get_mut(name) {
            Some(Var::Array(_)) => Err(VarError::IsArray),
            Some(Var::Scalar(slot)) => {
                // SAFETY: retain the new value, release the prior occupant
                // (MM-B.2). Order: retain-then-release is alias-safe (set x $x).
                unsafe {
                    obj::incr_ref_count(obj);
                    obj::decr_ref_count(*slot);
                }
                *slot = obj;
                Ok(())
            }
            // The declared-but-undefined marker (a self-link, installed by
            // `variable` — see `vars::make_variable_mapped`) is exactly the
            // undefined Var a first write defines; any other link the
            // coordinator would have followed.
            Some(Var::Link(l)) if l.name == name && l.elem.is_none() => {
                // SAFETY: fresh cell takes a +1 (the link owned nothing).
                unsafe { obj::incr_ref_count(obj) };
                self.put(name, Var::Scalar(obj));
                Ok(())
            }
            Some(Var::Link(_)) => unreachable!("the coordinator never lands on a link"),
            None => {
                // SAFETY: fresh cell takes a +1.
                unsafe { obj::incr_ref_count(obj) };
                self.put(name, Var::Scalar(obj));
                Ok(())
            }
        }
    }

    /// `set name` — the scalar's value (borrowed; the table keeps its +1).
    pub(crate) fn load_scalar(&self, name: &[u8]) -> Option<*mut TclObj> {
        match self.get(name) {
            Some(Var::Scalar(p)) => Some(*p),
            _ => None,
        }
    }

    /// `set name(key) value`. Errors if `name` is a scalar.
    pub(crate) fn store_elem(
        &mut self,
        name: &[u8],
        key: &[u8],
        obj: *mut TclObj,
    ) -> Result<(), VarError> {
        if let Some(slot) = self.slots.get(name).copied() {
            let cell = &mut self.cells[slot];
            match cell.var.as_mut() {
                Some(Var::Scalar(_)) => return Err(VarError::IsScalar),
                Some(Var::Array(map)) => {
                    // SAFETY: retain the new element value; release any prior one.
                    unsafe { obj::incr_ref_count(obj) };
                    let array = cell.array.as_mut().expect("array bindings").get_mut();
                    array.collect_released(map);
                    if let Some(old) = map.insert(key.to_vec(), obj) {
                        unsafe { obj::decr_ref_count(old) };
                    } else {
                        array.ensure_element(key);
                    }
                    return Ok(());
                }
                // The declared-but-undefined marker: the first element write
                // defines the array over it (see `store_scalar`).
                Some(Var::Link(l)) if l.name == name && l.elem.is_none() => {}
                Some(Var::Link(_)) => unreachable!("the coordinator never lands on a link"),
                None => {}
            }
        }
        let mut map = BTreeMap::new();
        unsafe { obj::incr_ref_count(obj) };
        map.insert(key.to_vec(), obj);
        self.put(name, Var::Array(map));
        Ok(())
    }

    /// `set name(key)` — borrowed.
    pub(crate) fn load_elem(&self, name: &[u8], key: &[u8]) -> Option<*mut TclObj> {
        match self.get(name) {
            Some(Var::Array(map)) => map.get(key).copied(),
            _ => None,
        }
    }

    /// As [`Self::load_elem`], or the array's default for a missing element,
    /// which stays missing.
    pub(crate) fn load_elem_or_default(&self, name: &[u8], key: &[u8]) -> Option<*mut TclObj> {
        self.load_elem(name, key)
            .or_else(|| self.array_default(name))
    }

    pub(crate) fn read_or_miss(
        &self,
        name: &[u8],
        key: Option<&[u8]>,
    ) -> Result<*mut TclObj, tcl_cmd_core::VarMiss> {
        use tcl_cmd_core::var::{classify_miss, VarShape};
        use tcl_cmd_core::{VarMiss, VarOp};

        let slot = *self.slots.get(name).ok_or(VarMiss::NoSuchVariable)?;
        let cell = &self.cells[slot];
        let shape = match (&cell.var, key) {
            (Some(Var::Scalar(value)), None) => return Ok(*value),
            (Some(Var::Array(values)), Some(key)) => {
                if let Some(&value) = values.get(key) {
                    return Ok(value);
                }
                VarShape::Array
            }
            (Some(Var::Array(_)), None) => VarShape::Array,
            (Some(Var::Scalar(_)), Some(_)) => VarShape::Scalar,
            _ if cell.is_bound() => VarShape::Undefined,
            _ => VarShape::Missing,
        };
        let physical_element = key.map(|key| {
            let (Some(Var::Array(values)), Some(array)) = (&cell.var, &cell.array) else {
                return false;
            };
            let mut array = array.borrow_mut();
            array.collect_released(values);
            array.elements.contains_key(key)
        });
        Err(classify_miss(VarOp::Read, shape, physical_element))
    }

    /// Remove the whole variable `name` (scalar or array); returns whether it
    /// existed. Releases every object it owned.
    pub(crate) fn remove(&mut self, name: &[u8]) -> bool {
        // A removed array drops its TIP 508 default too.
        self.unset_array_default(name);
        match self.take(name) {
            Some(v) => {
                v.release();
                true
            }
            None => false,
        }
    }

    /// Ensure `name` is an (at least empty) array — `array default set` creates
    /// the array even with no elements. Returns `Err(IsScalar)` if `name` is a
    /// scalar. (`IsScalar` reuses the closest existing variant; the caller maps
    /// it to the `array default set` message.)
    pub(crate) fn ensure_array(&mut self, name: &[u8]) -> Result<(), VarError> {
        match self.get(name) {
            Some(Var::Array(_)) => Ok(()),
            Some(Var::Scalar(_)) => Err(VarError::IsScalar),
            // The declared-but-undefined marker defines as an array here.
            Some(Var::Link(l)) if l.name == name && l.elem.is_none() => {
                self.put(name, Var::Array(BTreeMap::new()));
                Ok(())
            }
            Some(Var::Link(_)) => unreachable!("the coordinator never lands on a link"),
            None => {
                self.put(name, Var::Array(BTreeMap::new()));
                Ok(())
            }
        }
    }

    /// Create an undefined element for a variable trace. It occupies a hash
    /// entry without contributing to `array size` or `array names`.
    pub(crate) fn ensure_traced_element(
        &mut self,
        name: &[u8],
        key: &[u8],
    ) -> Result<(), VarError> {
        self.ensure_array(name)?;
        let cell = &mut self.cells[self.slots[name]];
        if let (Some(Var::Array(values)), Some(array)) = (&cell.var, &mut cell.array) {
            let array = array.get_mut();
            array.collect_released(values);
            array.ensure_element(key).traced = true;
        }
        Ok(())
    }

    /// Collect the undefined entry when its last trace is removed.
    pub(crate) fn discard_traced_element(&mut self, name: &[u8], key: &[u8]) {
        let Some(slot) = self.slots.get(name).copied() else {
            return;
        };
        let cell = &mut self.cells[slot];
        let (Some(Var::Array(values)), Some(array)) = (&cell.var, &mut cell.array) else {
            return;
        };
        let array = array.get_mut();
        if let Some(binding) = array.elements.get_mut(key) {
            binding.traced = false;
            array.collect_undefined(values, key);
        }
    }

    /// Remove one array element `name(key)`; distinguishes an undefined cell from a missing one.
    pub(crate) fn remove_elem(
        &mut self,
        name: &[u8],
        key: &[u8],
        invalidate_searches: bool,
    ) -> Result<(), tcl_cmd_core::VarMiss> {
        use tcl_cmd_core::var::{classify_miss, VarShape};
        use tcl_cmd_core::VarOp;
        let Some(slot) = self.slots.get(name).copied() else {
            return Err(classify_miss(VarOp::Unset, VarShape::Missing, Some(false)));
        };
        let cell = &mut self.cells[slot];
        let (Some(Var::Array(map)), Some(array)) = (&mut cell.var, &mut cell.array) else {
            let shape = if matches!(cell.var, Some(Var::Scalar(_))) {
                VarShape::Scalar
            } else {
                VarShape::Undefined
            };
            return Err(classify_miss(VarOp::Unset, shape, Some(false)));
        };
        let array = array.get_mut();
        array.collect_released(map);
        let present = array.elements.contains_key(key);
        if let Some(binding) = array.elements.get_mut(key) {
            binding.traced = false;
            if binding.is_retained() {
                if invalidate_searches {
                    array.state.invalidate_searches();
                }
            } else {
                array.elements.remove(key);
                array.state.remove(key);
            }
        }
        let Some(old) = map.remove(key) else {
            return Err(classify_miss(VarOp::Unset, VarShape::Array, Some(present)));
        };
        // SAFETY: the array element owned a +1; releasing balances it.
        unsafe { obj::decr_ref_count(old) };
        Ok(())
    }

    /// Install `link` under `name`, releasing any cell it replaces.
    pub(crate) fn insert_link(&mut self, name: &[u8], link: Link) {
        self.insert_link_with_origin(name, link, FrameLinkOrigin::Ordinary, None);
    }

    /// Install a link with its typed frame-binding origin and its `hold` on
    /// the target, if the target's table keeps one.
    pub(crate) fn insert_link_with_origin(
        &mut self,
        name: &[u8],
        link: Link,
        origin: FrameLinkOrigin,
        hold: Option<LinkHold>,
    ) {
        let slot = self.slot_for(name);
        let cell = &mut self.cells[slot];
        cell.link_origin = origin;
        cell.trace_only = false;
        cell.hold = hold;
        if cell.binding_id.is_none() {
            cell.binding_id = Some(fresh_var_id());
        }
        cell.array = None;
        if let Some(old) = cell.var.replace(Var::Link(link)) {
            old.release();
        }
    }

    /// Drop the link `name`, whose target stays.
    fn drop_link(&mut self, name: &[u8]) {
        let Some(&slot) = self.slots.get(name) else {
            return;
        };
        let cell = &mut self.cells[slot];
        if let Some(Var::Link(_)) = &cell.var {
            cell.var = None;
            cell.hold = None;
            cell.link_origin = FrameLinkOrigin::Ordinary;
        }
    }

    /// Whether `name` is an array variable here (the `set a` array-vs-scalar
    /// diagnostic; `array exists`).
    pub(crate) fn is_array(&self, name: &[u8]) -> bool {
        matches!(self.get(name), Some(Var::Array(_)))
    }

    /// Whether `name` is a defined scalar or array here (not a link) — the
    /// terminal check behind `info exists`.
    pub(crate) fn is_set(&self, name: &[u8]) -> bool {
        matches!(self.get(name), Some(Var::Scalar(_) | Var::Array(_)))
    }

    /// The names of the declared variables with a value.
    pub(crate) fn declared_names(&self) -> impl Iterator<Item = &[u8]> {
        self.names().into_iter().filter(|name| {
            let declared = |slot: &usize| self.cells[*slot].declared;
            self.is_set(name) && self.slots.get(*name).is_some_and(declared)
        })
    }

    /// Names of all variables in this table, sorted (`info vars`/`locals`/
    /// `globals`).
    pub(crate) fn names(&self) -> Vec<&[u8]> {
        self.iter().map(|(name, _)| name).collect()
    }

    /// Names that Tcl exposes through `info vars` and `info globals`.
    pub(crate) fn listed_names(&self) -> impl Iterator<Item = &[u8]> {
        self.slots.iter().filter_map(|(name, slot)| {
            let cell = &self.cells[*slot];
            (cell.var.is_some() && !cell.trace_only).then_some(name.as_slice())
        })
    }

    /// Names of the table's *direct* variables (scalars/arrays), excluding
    /// links (`global`/`upvar`/`variable` / auto-linked instance vars) — for
    /// `info locals`, which lists only true locals.
    pub(crate) fn non_link_names(&self) -> Vec<&[u8]> {
        self.iter()
            .filter(|(_, v)| !matches!(v, Var::Link(_)))
            .map(|(name, _)| name)
            .collect()
    }

    /// Element names of array `name` in `array names` order, that of its hash
    /// table; `None` if not an array.
    pub(crate) fn array_names(&self, name: &[u8]) -> Option<Vec<Vec<u8>>> {
        let cell = &self.cells[*self.slots.get(name)?];
        let Some(Var::Array(values)) = &cell.var else {
            return None;
        };
        Some(cell.array.as_ref().map_or_else(
            || values.keys().cloned().collect(),
            |array| {
                array
                    .borrow()
                    .state
                    .ordered_keys()
                    .into_iter()
                    .filter(|key| values.contains_key(*key))
                    .map(<[u8]>::to_vec)
                    .collect()
            },
        ))
    }

    /// Note that a read of the element `key` of the array `name` found no
    /// value.
    pub(crate) fn look_up_absent_element(&self, name: &[u8], key: &[u8]) {
        let Some(cell) = self.slots.get(name).map(|slot| &self.cells[*slot]) else {
            return;
        };
        if let (Some(Var::Array(_)), Some(array)) = (&cell.var, &cell.array) {
            array.borrow_mut().state.look_up_absent(key);
        }
    }

    /// Attached array entries, including entries held by a trace without a value.
    pub(crate) fn physical_array_names(&self, name: &[u8]) -> Option<Vec<Vec<u8>>> {
        let cell = &self.cells[*self.slots.get(name)?];
        let (Some(Var::Array(values)), Some(array)) = (&cell.var, &cell.array) else {
            return None;
        };
        let mut array = array.borrow_mut();
        array.collect_released(values);
        Some(array.elements.keys().cloned().collect())
    }

    pub(crate) fn with_array_state<T>(
        &self,
        name: &[u8],
        id: VarId,
        operation: impl FnOnce(&ArrayState, &dyn Fn(&[u8]) -> bool) -> T,
    ) -> Option<T> {
        let cell = self.cells.get(*self.slots.get(name)?)?;
        if cell.binding_id != Some(id) {
            return None;
        }
        let Var::Array(elements) = cell.var.as_ref()? else {
            return None;
        };
        let mut array = cell.array.as_ref()?.borrow_mut();
        array.collect_released(elements);
        Some(operation(&array.state, &|key| elements.contains_key(key)))
    }
}

impl Drop for VarTable {
    /// Release every object every cell owns, so a dropped frame/namespace never
    /// leaks.
    fn drop(&mut self) {
        for cell in std::mem::take(&mut self.cells) {
            if let Some(var) = cell.var {
                var.release();
            }
        }
        for (_, obj) in std::mem::take(&mut self.array_defaults) {
            // SAFETY: balances the +2 taken in `set_array_default`.
            unsafe {
                obj::decr_ref_count(obj);
                obj::decr_ref_count(obj);
            }
        }
    }
}

// FrameStack — the proc call frames (level 0 is the global context).

/// One call frame: its local variable table, absolute level, and the namespace
/// it runs in (so `uplevel` can restore the target frame's namespace context —
/// the `CallFrame.nsPtr` analogue).
struct Frame {
    table: VarTable,
    /// Compile-time slot index → the [`VarTable`] cell slot it is bound to.
    /// Indexed and named access address the *same* cell, so dynamic Tcl code
    /// (`info vars`, `upvar`, `trace`, `unset`) observes exactly what generated
    /// `tcl_codegen_slot_*` calls do — and an indexed access costs one array
    /// index rather than a name clone plus an ordered lookup.
    compiled_slots: Vec<Option<usize>>,
    /// The logical call level (`info level`, `upvar`/`uplevel` arithmetic) — the
    /// invoking var-frame's level + 1, **not** the stack index. They diverge
    /// when a proc is invoked while `uplevel` has redirected the active frame:
    /// e.g. `uplevel 1 [list SomeProc …]` (tcltest's idiom) pushes `SomeProc` at
    /// a deeper stack index but logical level `target+1`.
    level: usize,
    ns: NsId,
    /// The command words that invoked this frame (`info level N`): the proc name
    /// followed by its arguments. Empty for the global frame.
    words: Rc<[Owned]>,
    /// Whether this is a *proc* call frame (its own local variables) versus a
    /// *namespace* frame (`namespace eval`/`inscope` — unqualified names resolve
    /// to the namespace, not frame-local). The global frame is non-proc.
    is_proc: bool,
    /// The `active_level` to restore when this frame is popped (the var-frame in
    /// effect when it was pushed). Restores correctly even when the push
    /// happened under an `uplevel` redirection.
    saved_active: usize,
    /// The procedure body this frame activates, whose compiled locals a
    /// script the release compiles in the frame can reach (C's
    /// `localCachePtr`).
    unit: Option<Rc<crate::compiled_locals::ProcUnit>>,
    tailcall: Option<TailCall>,
}

/// A command that replaces the procedure that scheduled it.
pub(crate) struct TailCall {
    /// The namespace its name is resolved in.
    pub(crate) ns: NsId,
    pub(crate) words: Vec<crate::obj::Owned>,
}

impl Frame {
    fn new(level: usize, ns: NsId) -> Self {
        Frame {
            table: VarTable::default(),
            compiled_slots: Vec::new(),
            level,
            ns,
            words: Rc::from([]),
            is_proc: false,
            saved_active: 0,
            unit: None,
            tailcall: None,
        }
    }
}

/// The call-frame stack. `frames[0]` is the global *level* (its own table stays
/// empty — global variables live in the global **namespace's** table, which the
/// coordinator routes to). `active_level` is the frame whose variables are
/// currently visible (the `varFramePtr` analogue): normally the top, but
/// `uplevel` points it at an enclosing frame for the duration of a body. Frame
/// index == level.
pub struct FrameStack {
    frames: Vec<Frame>,
    active_level: usize,
}

impl Default for FrameStack {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameStack {
    /// A new stack with just the global level (0), in the global namespace.
    pub fn new() -> Self {
        FrameStack {
            frames: vec![Frame::new(0, crate::namespace::GLOBAL)],
            active_level: 0,
        }
    }

    /// The **active** variable frame level (`varFramePtr`); what unqualified
    /// names resolve against. Normally the top frame, but `uplevel` redirects it.
    pub fn current_level(&self) -> usize {
        self.active_level
    }

    /// Whether the active frame is a proc call frame. Unqualified names resolve
    /// frame-local only here; at global / `namespace eval` scope they resolve to
    /// the current namespace.
    pub fn in_proc(&self) -> bool {
        self.index_of_level(self.active_level)
            .is_some_and(|i| self.frames[i].is_proc)
    }

    /// Whether the frame at logical `level` is a proc call frame (vs the global
    /// or a `namespace eval` frame) — the frame-addressed analogue of
    /// [`in_proc`](Self::in_proc), for `FrameId`-addressed variable access.
    pub(crate) fn is_proc_at(&self, level: usize) -> bool {
        self.index_of_level(level)
            .is_some_and(|i| self.frames[i].is_proc)
    }

    /// The true top-of-stack level (`framePtr`), independent of any `uplevel`
    /// redirection of the active level.
    pub fn top_level(&self) -> usize {
        self.frames.last().map_or(0, |f| f.level)
    }

    /// Push a new proc call frame running in namespace `ns`; returns its level
    /// and makes it the active frame.
    pub fn push(&mut self, ns: NsId) -> usize {
        let level = self.active_level + 1;
        let mut f = Frame::new(level, ns);
        f.is_proc = true;
        f.saved_active = self.active_level;
        self.frames.push(f);
        self.active_level = level;
        level
    }

    /// Record the procedure body the top frame activates.
    pub(crate) fn set_unit(&mut self, unit: Rc<crate::compiled_locals::ProcUnit>) {
        if let Some(frame) = self.frames.last_mut() {
            frame.unit = Some(unit);
        }
    }

    /// The procedure body the active variable frame activates, if it is a
    /// procedure frame whose body is recorded.
    pub(crate) fn active_unit(&self) -> Option<Rc<crate::compiled_locals::ProcUnit>> {
        self.index_of_level(self.active_level)
            .and_then(|i| self.frames[i].unit.clone())
    }

    /// Push a *namespace* frame (`namespace eval`/`inscope`): a new scope whose
    /// unqualified variables resolve to the namespace (not frame-local). Returns
    /// its level and makes it active.
    pub fn push_namespace(&mut self, ns: NsId) -> usize {
        let level = self.active_level + 1;
        let mut f = Frame::new(level, ns); // is_proc = false
        f.saved_active = self.active_level;
        self.frames.push(f);
        self.active_level = level;
        level
    }

    /// Schedule `call` in place of the active procedure, or drop what is
    /// scheduled there.
    pub(crate) fn set_tailcall(&mut self, call: Option<TailCall>) {
        let index = self.current_frame_index();
        self.frames[index].tailcall = call;
    }

    /// What was scheduled in place of the frame about to be popped.
    pub(crate) fn take_tailcall(&mut self) -> Option<TailCall> {
        self.frames.last_mut()?.tailcall.take()
    }

    /// Pop the current (top) frame, releasing its locals (via `VarTable::drop`),
    /// and restore the active level to whatever was in effect when it was pushed
    /// (correct even under an `uplevel` redirection). The global level is never
    /// popped. Returns the namespace the popped frame was running in — the
    /// activation C's `Tcl_PopCallFrame` gives back to the namespace token.
    pub fn pop(&mut self) -> Option<NsId> {
        if self.frames.len() > 1 {
            let f = self.frames.pop().expect("non-global frame");
            self.active_level = f.saved_active;
            return Some(f.ns);
        }
        None
    }

    /// The frames there are: the index the next one gets.
    pub(crate) fn depth(&self) -> usize {
        self.frames.len()
    }

    /// The stack index of the topmost frame with logical `level` (levels are not
    /// stack indices once `uplevel` is in play; the most recent wins).
    pub(crate) fn index_of_level(&self, level: usize) -> Option<usize> {
        self.frames.iter().rposition(|f| f.level == level)
    }

    /// The stack index of the current active (var) frame — the identity a new
    /// `CmdFrame` records as its CallFrame (C's `framePtr->framePtr`).
    pub(crate) fn current_frame_index(&self) -> usize {
        self.index_of_level(self.active_level).unwrap_or(0)
    }

    /// The set of stack indices on the active frame's caller chain (C's
    /// `callerVarPtr` walk from `varFramePtr`). Each frame's caller is the topmost
    /// frame *below* it at the level that was active when it was pushed
    /// (`saved_active`) — so an `uplevel`-redirected call's chain skips the frame
    /// it bypassed, even when that frame shares a level. Used by `info frame` to
    /// decide whether to report a frame's `level`.
    pub(crate) fn caller_chain_indices(&self) -> std::collections::HashSet<usize> {
        let mut set = std::collections::HashSet::new();
        let mut idx = self.current_frame_index();
        loop {
            if !set.insert(idx) || idx == 0 {
                break;
            }
            let caller_level = self.frames[idx].saved_active;
            match self.frames[..idx]
                .iter()
                .rposition(|f| f.level == caller_level)
            {
                Some(c) => idx = c,
                None => break,
            }
        }
        set
    }

    /// Redirect the active variable frame to `level` (for `uplevel`), returning
    /// the previous active level so the caller can restore it.
    pub fn set_active_level(&mut self, level: usize) -> usize {
        let prev = self.active_level;
        self.active_level = level;
        prev
    }

    /// Record the invoking command words on the top frame (`info level N`).
    pub(crate) fn set_words(&mut self, words: Rc<[Owned]>) {
        if let Some(f) = self.frames.last_mut() {
            f.words = words;
        }
    }

    /// The command words that invoked frame `level` (`info level N`); empty if
    /// the level has none (e.g. the global frame).
    pub(crate) fn words_at(&self, level: usize) -> Option<&Rc<[Owned]>> {
        let i = self.index_of_level(level)?;
        Some(&self.frames[i].words)
    }

    /// The namespace frame `level` runs in (for `uplevel` ns restoration).
    pub fn frame_ns(&self, level: usize) -> NsId {
        self.index_of_level(level)
            .map_or(crate::namespace::GLOBAL, |i| self.frames[i].ns)
    }

    /// Bind a generated-code slot to `name`'s cell in the active frame,
    /// reserving that cell if the name has none yet.
    pub(crate) fn bind_compiled_slot(&mut self, slot: usize, name: &[u8]) {
        let Some(i) = self.index_of_level(self.active_level) else {
            return;
        };
        let cell = self.frames[i].table.slot_for(name);
        let slots = &mut self.frames[i].compiled_slots;
        if slots.len() <= slot {
            slots.resize(slot + 1, None);
        }
        slots[slot] = Some(cell);
    }

    /// The active frame's table cell a generated-code slot is bound to.
    fn compiled_cell(&self, slot: usize) -> Option<(usize, usize)> {
        let i = self.index_of_level(self.active_level)?;
        let cell = (*self.frames[i].compiled_slots.get(slot)?)?;
        Some((i, cell))
    }

    /// Tcl-visible name associated with a generated-code slot.
    pub(crate) fn compiled_slot_name(&self, slot: usize) -> Option<&[u8]> {
        let (frame, cell) = self.compiled_cell(slot)?;
        self.frames[frame].table.slot_name(cell)
    }

    /// The cached trace answer for the cell a generated-code slot addresses.
    pub(crate) fn compiled_slot_trace_flag(&self, slot: usize, epoch: u64) -> Option<bool> {
        let (frame, cell) = self.compiled_cell(slot)?;
        self.frames[frame].table.cached_trace_flag(cell, epoch)
    }

    /// Record the trace answer for the cell a generated-code slot addresses.
    pub(crate) fn set_compiled_slot_trace_flag(&self, slot: usize, epoch: u64, traced: bool) {
        if let Some((frame, cell)) = self.compiled_cell(slot) {
            self.frames[frame]
                .table
                .set_cached_trace_flag(cell, epoch, traced);
        }
    }

    /// The variable a generated-code slot addresses — the O(1) read behind
    /// `tcl_codegen_slot_get`. `None` when the slot is unbound or its cell is
    /// currently undefined; a [`Var::Link`] is returned as-is so the caller can
    /// decline the fast path and take the coordinator's link walk.
    pub(crate) fn compiled_slot_var(&self, slot: usize) -> Option<&Var> {
        let (frame, cell) = self.compiled_cell(slot)?;
        self.frames[frame].table.cell_at(cell)
    }

    /// Local variable names of the active frame, sorted (`info locals`).
    pub(crate) fn local_names(&self) -> Vec<Vec<u8>> {
        self.index_of_level(self.active_level)
            .map(|i| {
                self.frames[i]
                    .table
                    .listed_names()
                    .map(<[u8]>::to_vec)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `info locals` — the active frame's true local variables (no links).
    pub(crate) fn local_names_no_links(&self) -> Vec<Vec<u8>> {
        self.index_of_level(self.active_level)
            .map(|i| {
                self.frames[i]
                    .table
                    .non_link_names()
                    .into_iter()
                    .map(<[u8]>::to_vec)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Direct `const` bindings in the active frame (`info consts`).
    pub(crate) fn const_names(&self) -> Vec<Vec<u8>> {
        self.index_of_level(self.active_level)
            .map(|i| {
                self.frames[i]
                    .table
                    .const_names()
                    .into_iter()
                    .map(<[u8]>::to_vec)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The procedure body that the frame at `index` activates.
    pub(crate) fn unit_at(&self, index: usize) -> Option<Rc<crate::compiled_locals::ProcUnit>> {
        self.frames.get(index)?.unit.clone()
    }

    /// The names of the automatic `TclOO` instance links of the frame at
    /// `index`.
    pub(crate) fn tcloo_instance_names_at(&self, index: usize) -> Vec<Vec<u8>> {
        let table = self.frames.get(index).map(|frame| &frame.table);
        let links = table.map_or_else(Vec::new, VarTable::tcloo_instance_links);
        links.into_iter().map(|(name, _)| name.to_vec()).collect()
    }

    /// Drop the link `name` of the frame at `index`.
    pub(crate) fn drop_link_at(&mut self, index: usize, name: &[u8]) {
        if let Some(frame) = self.frames.get_mut(index) {
            frame.table.drop_link(name);
        }
    }

    /// Automatic `TclOO` instance links in the active method frame.
    pub(crate) fn tcloo_instance_links(&self) -> Vec<(Vec<u8>, Link)> {
        self.index_of_level(self.active_level)
            .map(|i| {
                self.frames[i]
                    .table
                    .tcloo_instance_links()
                    .into_iter()
                    .map(|(name, link)| (name.to_vec(), link.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The variable table at `level` (read).
    pub(crate) fn table(&self, level: usize) -> Option<&VarTable> {
        let i = self.index_of_level(level)?;
        Some(&self.frames[i].table)
    }

    /// The variable table at `level` (mutable).
    pub(crate) fn table_mut(&mut self, level: usize) -> Option<&mut VarTable> {
        let i = self.index_of_level(level)?;
        Some(&mut self.frames[i].table)
    }
}

/// Split `a(b)` into (`a`, `Some(b)`); a plain name yields (`name`, `None`).
/// The command layer uses this to route `set a(k)` / `unset a(k)` to the array
/// element ops. `TclObjLookupVarEx`'s rule comes from the shared naming owner,
/// so a zero-length array name (`(x)`) stays an element reference here and in
/// the VM alike.
pub(crate) fn split_array_ref(name: &[u8]) -> (Vec<u8>, Option<Vec<u8>>) {
    match tcl_syntax::naming::split_element_ref_bytes(name) {
        Some((base, elem)) => (base.to_vec(), Some(elem.to_vec())),
        None => (name.to_vec(), None),
    }
}
