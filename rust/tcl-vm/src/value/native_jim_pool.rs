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

//! Actual Jim allocator births and neutral cmdNameObj header observations.

use super::{
    NativeObjectLifetimeLease, NativeValueHandleOwnership, Obj, ObjectRepresentations, Value,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use tcl_runtime_api::jim_object_pool::{
    JimNeutralHeaderObservation, JimObjectPool, JimObjectPoolAllocation,
};
use tcl_runtime_api::native_object_incarnation::NativeObjectIncarnation;
use tcl_syntax::value::ValueError;

type Header = Rc<RefCell<Weak<Obj>>>;
pub(crate) struct JimPool(JimObjectPool<Header>);
impl JimPool {
    pub(super) fn new(reusable: bool) -> Self {
        Self(JimObjectPool::new(reusable))
    }
    pub(super) fn retire(&self) {
        self.0.retire();
    }
}

pub(super) struct ActualAllocation {
    stamp: JimObjectPoolAllocation<Header>,
    pool: Weak<JimPool>,
}
impl ActualAllocation {
    pub(super) fn release(self) {
        if let Some(pool) = self.pool.upgrade() {
            let _ = pool.0.release(self.stamp);
        }
    }
}
struct EnteredAllocator {
    pool: Option<Rc<JimPool>>,
    current: Rc<dyn Fn() -> bool>,
}
thread_local! {
    static ENTERED: RefCell<Vec<Rc<EnteredAllocator>>> = const { RefCell::new(Vec::new()) };
    /// The one entry every unpooled scope pushes: it shadows an outer pool and
    /// never allocates, so its scopes need not be told apart.
    static UNPOOLED: Rc<EnteredAllocator> = Rc::new(EnteredAllocator {
        pool: None,
        current: Rc::new(|| false),
    });
}
#[derive(Clone)]
pub(crate) struct JimAllocationScope {
    owner: Rc<ScopeOwner>,
}
struct ScopeOwner(Rc<EnteredAllocator>);
impl JimAllocationScope {
    pub(crate) fn enter(pool: Option<Rc<JimPool>>, current: Rc<dyn Fn() -> bool>) -> Self {
        let Some(pool) = pool else {
            return Self::unpooled();
        };
        let entered = Rc::new(EnteredAllocator {
            pool: Some(pool),
            current,
        });
        ENTERED.with(|stack| stack.borrow_mut().push(Rc::clone(&entered)));
        Self {
            owner: Rc::new(ScopeOwner(entered)),
        }
    }

    /// A scope in which constructed objects are unpooled.
    pub(crate) fn unpooled() -> Self {
        let entered = UNPOOLED.with(Rc::clone);
        ENTERED.with(|stack| stack.borrow_mut().push(Rc::clone(&entered)));
        Self {
            owner: Rc::new(ScopeOwner(entered)),
        }
    }
}
impl JimAllocationScope {
    pub(crate) fn is_unpooled(&self) -> bool {
        UNPOOLED.with(|unpooled| Rc::ptr_eq(&self.owner.0, unpooled))
    }

    /// Whether the innermost entered allocator is the shared unpooled entry,
    /// so entering another unpooled scope would change nothing.
    pub(crate) fn innermost_is_unpooled() -> bool {
        ENTERED
            .try_with(|stack| {
                stack
                    .borrow()
                    .last()
                    .is_some_and(|top| UNPOOLED.with(|unpooled| Rc::ptr_eq(top, unpooled)))
            })
            .unwrap_or(false)
    }
}
impl Drop for ScopeOwner {
    fn drop(&mut self) {
        // During thread exit the stack may already be destroyed; then there
        // is nothing left to unwind, and touching it would panic in a
        // destructor.
        let removed = ENTERED.try_with(|stack| {
            let mut stack = stack.borrow_mut();
            let index = stack
                .iter()
                .rposition(|entry| Rc::ptr_eq(entry, &self.0))
                .expect("entered allocator");
            stack.remove(index)
        });
        drop(removed);
    }
}

pub(super) fn construct(parts: ObjectRepresentations) -> Rc<Obj> {
    // No entered allocator survives the stack's own destruction at thread
    // exit: a value constructed then is an ordinary unpooled one.
    let entered = ENTERED
        .try_with(|stack| stack.borrow().last().cloned())
        .ok()
        .flatten();
    let allocation = entered.filter(|entry| (entry.current)()).and_then(|entry| {
        let pool = entry.pool.as_ref()?;
        pool.0
            .allocate(|| Rc::new(RefCell::new(Weak::new())))
            .ok()
            .map(|stamp| ActualAllocation {
                stamp,
                pool: Rc::downgrade(pool),
            })
    });
    let incarnation = allocation
        .as_ref()
        .map_or_else(NativeObjectIncarnation::fresh, |allocation| {
            allocation.stamp.incarnation().clone()
        });
    let object = Rc::new(Obj {
        jim_allocation: RefCell::new(allocation),
        incarnation,
        lifetime_pins: Cell::new(0),
        host_lifetime_pins: Cell::new(0),
        retired: Cell::new(false),
        string: parts.string,
        string_storage: parts.string_storage,
        intrep: parts.intrep,
        double_format: parts.double_format,
        source_location: parts.source_location,
        jim_context: parts.jim_context,
    });
    if let Some(allocation) = object.jim_allocation.borrow().as_ref() {
        *allocation
            .stamp
            .header()
            .expect("current constructor birth")
            .borrow_mut() = Rc::downgrade(&object);
    }
    object
}

pub(super) fn validate_allocator(value: &Value, actual: &Rc<JimPool>) -> Result<(), ValueError> {
    value.check_native_header()?;
    if value
        .0
        .jim_allocation
        .borrow()
        .as_ref()
        .is_some_and(|allocation| {
            !allocation
                .pool
                .upgrade()
                .is_some_and(|pool| Rc::ptr_eq(&pool, actual))
        })
    {
        return Err(ValueError::CommandProtocolUnavailable(
            "original Jim constructor allocator",
        ));
    }
    Ok(())
}

#[derive(Clone)]
pub(crate) struct JimHeaderObservation(JimNeutralHeaderObservation<Header>);

#[derive(Clone)]
pub(crate) enum JimCommandNameObservation {
    Exact(NativeObjectLifetimeLease),
    Resident(JimHeaderObservation),
}
impl JimCommandNameObservation {
    pub(crate) fn capture(original: &Value) -> Result<Self, ValueError> {
        original.check_native_header()?;
        let observed = original
            .0
            .jim_allocation
            .borrow()
            .as_ref()
            .map(|allocation| {
                allocation
                    .stamp
                    .observe_header()
                    .map(|header| Self::Resident(JimHeaderObservation(header)))
                    .map_err(|_| {
                        ValueError::CommandProtocolUnavailable("original Jim observed header")
                    })
            })
            .transpose()?;
        Ok(observed.unwrap_or_else(|| Self::Exact(original.native_lifetime_lease())))
    }
    pub(crate) fn current(&self) -> Result<Value, ValueError> {
        match self {
            Self::Exact(original) => {
                original.value().check_native_header()?;
                if original.value().native_object_reference_count() == 0 {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "original Jim observed name has no live Native role",
                    ));
                }
                Ok(original.value().clone())
            }
            Self::Resident(observed) => {
                let resident = observed.0.current_resident().map_err(|_| {
                    ValueError::CommandProtocolUnavailable("retired original Jim header resident")
                })?;
                let object = resident
                    .header()
                    .map_err(|_| {
                        ValueError::CommandProtocolUnavailable("original Jim header resident")
                    })?
                    .borrow()
                    .upgrade()
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "original Jim resident allocation",
                    ))?;
                // The temporary Rc is the selected output reference; it cannot alone certify an old rc0 header.
                if object.retired.get()
                    || !object.incarnation.same_as(resident.incarnation())
                    || Rc::strong_count(&object) <= object.lifetime_pins.get() + 1
                {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "original Jim resident has no live Native role",
                    ));
                }
                Ok(Value(object, NativeValueHandleOwnership::Reference))
            }
        }
    }
}
