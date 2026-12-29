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
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tcl array search cursors and hash statistics, owned by the physical array.

use std::cell::RefCell;
use std::rc::Rc;

use tcl_dialect::TclVersion;
use tcl_runtime_api::{ArrayTarget, Frames, VarStore};
use tcl_syntax::list::join_list;
use tcl_syntax::number::scan_c_unsigned_decimal_prefix;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::namespace::TclStringHashOrder;

struct Cursor {
    id: u32,
    handle: String,
    keys: Rc<[Vec<u8>]>,
    position: usize,
}

#[derive(Default)]
struct Searches {
    cursors: Vec<Cursor>,
    keys: Option<Rc<[Vec<u8>]>>,
}

/// Hash layout and active Tcl searches for one array binding. Replacing the
/// array drops both the cursors and the history of the hash table's growth.
pub struct ArrayState {
    order: TclStringHashOrder,
    searches: RefCell<Searches>,
}

impl Default for ArrayState {
    fn default() -> Self {
        Self {
            order: TclStringHashOrder::for_tcl_text_keys(),
            searches: RefCell::default(),
        }
    }
}

impl ArrayState {
    /// Record a physical element entry, including an attached undefined cell.
    pub fn insert(&mut self, key: &[u8]) {
        if self.order.insert(key) {
            self.invalidate_searches();
        }
    }

    /// Unlink a physical element entry.
    pub fn remove(&mut self, key: &[u8]) {
        if self.order.remove(key) {
            self.invalidate_searches();
        }
    }

    /// Collect an undefined element. Existing cursors skip the missing entry
    /// when they reach it, and subsequent searches start with the live table.
    pub fn discard_undefined(&mut self, key: &[u8]) {
        if self.order.remove(key) {
            self.searches.get_mut().keys = None;
        }
    }

    /// An explicit element unset also cancels searches when a link or trace
    /// retains the physical entry.
    pub fn invalidate_searches(&mut self) {
        *self.searches.get_mut() = Searches::default();
    }

    /// A lookup of `key` that finds no value. C creates the entry and then
    /// collects it (`TclLookupArrayElement`), which can grow the table and
    /// ends every search.
    pub fn look_up_absent(&mut self, key: &[u8]) {
        if self.order.insert(key) {
            self.order.remove(key);
            self.invalidate_searches();
        }
    }

    /// The element names in `array names` order, undefined entries included.
    #[must_use]
    pub fn ordered_keys(&self) -> Vec<&[u8]> {
        self.order.keys()
    }

    fn start(&self, name: &str) -> String {
        let mut searches = self.searches.borrow_mut();
        let id = searches.cursors.last().map_or(1, |cursor| cursor.id + 1);
        let handle = format!("s-{id}-{name}");
        let keys = searches
            .keys
            .get_or_insert_with(|| self.order.keys().into_iter().map(<[u8]>::to_vec).collect())
            .clone();
        searches.cursors.push(Cursor {
            id,
            handle: handle.clone(),
            keys,
            position: 0,
        });
        handle
    }

    fn statistics(&self, release: TclVersion) -> String {
        // Tcl 8.4 accumulates 0/0 on an empty table (Tcl_HashStats).
        if release == TclVersion::V8_4 {
            self.order.statistics_with_empty_average("-nan")
        } else {
            self.order.statistics()
        }
    }

    fn continue_search(
        &self,
        request: SearchRequest,
        name: &str,
        handle: &str,
        release: TclVersion,
        is_defined: &dyn Fn(&[u8]) -> bool,
    ) -> Result<SearchResult, CmdError> {
        let mut searches = self.searches.borrow_mut();
        let index = find_cursor(&searches.cursors, name, handle, release)?;
        if request == SearchRequest::Done {
            searches.cursors.remove(index);
            if searches.cursors.is_empty() {
                searches.keys = None;
            }
            return Ok(SearchResult::Empty);
        }

        let cursor = &mut searches.cursors[index];
        while let Some(key) = cursor.keys.get(cursor.position) {
            if is_defined(key) {
                return if request == SearchRequest::AnyMore {
                    Ok(SearchResult::More(true))
                } else {
                    cursor.position += 1;
                    Ok(SearchResult::Key(key.clone()))
                };
            }
            cursor.position += 1;
        }
        Ok(if request == SearchRequest::AnyMore {
            SearchResult::More(false)
        } else {
            SearchResult::Empty
        })
    }
}

/// Access an array through the binding retained across its operation trace.
/// The definedness check reads element storage without firing variable traces.
pub trait ArraySearchStore: VarStore {
    /// Use the selected array's metadata and its physical element table.
    fn with_array_state<T>(
        &self,
        target: &ArrayTarget,
        operation: impl FnOnce(&ArrayState, &dyn Fn(&[u8]) -> bool) -> T,
    ) -> Option<T>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchRequest {
    AnyMore,
    Done,
    Next,
    Start,
    Statistics,
}

impl SearchRequest {
    fn from_member(member: &str) -> Option<Self> {
        match member {
            "anymore" => Some(Self::AnyMore),
            "donesearch" => Some(Self::Done),
            "nextelement" => Some(Self::Next),
            "startsearch" => Some(Self::Start),
            "statistics" => Some(Self::Statistics),
            _ => None,
        }
    }

    const fn takes_handle(self) -> bool {
        matches!(self, Self::AnyMore | Self::Done | Self::Next)
    }
}

enum SearchResult {
    More(bool),
    Key(Vec<u8>),
    Text(String),
    Empty,
}

/// Dispatch the search and statistics members. Tcl 8.4 and 8.5 ignore surplus
/// arguments to statistics. The other members enforce their exact arities.
pub fn dispatch<O, V>(
    ops: &mut O,
    member: &str,
    args: &[V],
    located: Option<&ArrayTarget>,
    release: TclVersion,
) -> Option<Result<V, CmdError>>
where
    O: ValueOps<Value = V> + ArraySearchStore<Value = V> + Frames,
    V: Clone,
{
    let request = SearchRequest::from_member(member)?;
    let (name, handle) = match (request.takes_handle(), args) {
        (true, [name, handle]) => (name, Some(ops.as_str(handle))),
        (false, [name]) => (name, None),
        (false, [name, ..])
            if request == SearchRequest::Statistics && release < TclVersion::V8_6 =>
        {
            (name, None)
        }
        _ => {
            let invoked = format!("array {member}");
            return Some(Err(super::wrong_args(&invoked, super::operands(member))));
        }
    };
    let name = ops.as_str(name);
    let target = super::locate(ops, &name, located);
    let result = ops.with_array_state(&target, |state, is_defined| match request {
        SearchRequest::Start => Ok(SearchResult::Text(state.start(&name))),
        SearchRequest::Statistics => Ok(SearchResult::Text(state.statistics(release))),
        _ => state.continue_search(
            request,
            &name,
            handle.as_deref().expect("search operations take a handle"),
            release,
            is_defined,
        ),
    });
    Some(match result {
        Some(Ok(SearchResult::More(more))) => Ok(ops.new_bool(more)),
        Some(Ok(SearchResult::Key(key))) => Ok(ops.new_bytes(&key)),
        Some(Ok(SearchResult::Text(text))) => Ok(ops.new_string(text)),
        Some(Ok(SearchResult::Empty)) => Ok(ops.empty()),
        Some(Err(error)) => Err(error),
        None => Err(lookup_error(
            format!("\"{name}\" isn't an array"),
            "ARRAY",
            &name,
        )),
    })
}

fn find_cursor(
    cursors: &[Cursor],
    name: &str,
    handle: &str,
    release: TclVersion,
) -> Result<usize, CmdError> {
    // Tcl 9 accepts the exact active handle before validating its suffix.
    if release >= TclVersion::V9_0
        && let Some(index) = cursors.iter().position(|cursor| cursor.handle == handle)
    {
        return Ok(index);
    }
    let Some((id, suffix)) = parse_handle(handle) else {
        let message = format!("illegal search identifier \"{handle}\"");
        return Err(if release < TclVersion::V8_6 {
            CmdError::new(message)
        } else {
            lookup_error(message, "ARRAYSEARCH", handle)
        });
    };
    if suffix != name {
        return Err(lookup_error(
            format!("search identifier \"{handle}\" isn't for variable \"{name}\""),
            "ARRAYSEARCH",
            handle,
        ));
    }
    if release < TclVersion::V9_0
        && let Some(index) = cursors.iter().position(|cursor| cursor.id == id)
    {
        return Ok(index);
    }
    Err(lookup_error(
        format!("couldn't find search \"{handle}\""),
        "ARRAYSEARCH",
        handle,
    ))
}

fn parse_handle(handle: &str) -> Option<(u32, &str)> {
    // ParseSearchId uses base-10 strtoul and stores the low C int bits.
    let (value, suffix) = scan_c_unsigned_decimal_prefix(handle.strip_prefix("s-")?)?;
    let id = u32::try_from(value & u64::from(u32::MAX)).expect("masked to 32 bits");
    Some((id, suffix.strip_prefix('-')?))
}

fn lookup_error(message: String, kind: &str, name: &str) -> CmdError {
    CmdError::with_error_code(message, join_list(["TCL", "LOOKUP", kind, name]))
}
