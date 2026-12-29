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

//! How much of this thread's stack is left, which decides how deep Tcl code may nest.

/// What a nested evaluation must leave for the commands it runs.
const RESERVE: usize = 768 * 1024;

/// Whether this thread has room for one more nested evaluation. False where
/// the system does not say how large the stack is.
pub(super) fn has_room() -> bool {
    thread_local! {
        static LOWEST: Option<usize> = lowest_address();
    }
    #[cfg(test)]
    if full_stack::PRETENDED.get() {
        return false;
    }
    let here = std::hint::black_box(0_u8);
    let here = std::ptr::from_ref(&here).addr();
    LOWEST.with(|lowest| lowest.is_some_and(|lowest| here.saturating_sub(lowest) > RESERVE))
}

#[cfg(target_os = "linux")]
fn lowest_address() -> Option<usize> {
    let mut attributes = std::mem::MaybeUninit::<libc::pthread_attr_t>::uninit();
    let mut address = std::ptr::null_mut();
    let mut size = 0;
    // SAFETY: `pthread_getattr_np` fills the attributes when it returns 0, and
    // they are read and destroyed only then.
    unsafe {
        if libc::pthread_getattr_np(libc::pthread_self(), attributes.as_mut_ptr()) != 0 {
            return None;
        }
        let read = libc::pthread_attr_getstack(attributes.as_ptr(), &mut address, &mut size);
        libc::pthread_attr_destroy(attributes.as_mut_ptr());
        (read == 0).then(|| address.addr())
    }
}

#[cfg(target_vendor = "apple")]
fn lowest_address() -> Option<usize> {
    // SAFETY: both calls only read the running thread's own record.
    let (highest, size) = unsafe {
        let thread = libc::pthread_self();
        (
            libc::pthread_get_stackaddr_np(thread).addr(),
            libc::pthread_get_stacksize_np(thread),
        )
    };
    highest.checked_sub(size)
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
fn lowest_address() -> Option<usize> {
    None
}

/// Lets a test reach the nesting limit of a small thread on any thread.
#[cfg(test)]
pub(crate) mod full_stack {
    thread_local! {
        pub(super) static PRETENDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// This thread's stack counts as full until this is dropped.
    pub(crate) struct Pretended(());

    pub(crate) fn pretend() -> Pretended {
        PRETENDED.set(true);
        Pretended(())
    }

    impl Drop for Pretended {
        fn drop(&mut self) {
            PRETENDED.set(false);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::has_room;

    #[test]
    fn a_large_stack_has_room_and_a_small_one_has_not() {
        let room = |size| {
            std::thread::Builder::new()
                .stack_size(size)
                .spawn(has_room)
                .unwrap()
                .join()
                .unwrap()
        };
        assert!(room(4 * 1024 * 1024));
        assert!(!room(256 * 1024));
    }
}
