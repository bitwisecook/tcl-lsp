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

//! The extents that reach a source offset, among those that start before it.
//!
//! Source extents mostly nest, so a long body holds many short siblings
//! inside one long extent. Walking back over every sibling to find the
//! enclosing one costs the whole body for each query; this follows, from
//! each extent, the nearest earlier one that ends later.

#[derive(Debug)]
pub(super) struct CoveringExtents {
    /// Each extent's end, in ascending order of start.
    ends: Vec<u32>,
    /// The nearest earlier extent that ends later than this one.
    outer: Vec<Option<usize>>,
}

impl CoveringExtents {
    /// `ends` in ascending order of the extents' starts.
    pub(super) fn new(ends: Vec<u32>) -> Self {
        let mut outer: Vec<Option<usize>> = Vec::with_capacity(ends.len());
        for (at, end) in ends.iter().enumerate() {
            let mut candidate = at.checked_sub(1);
            while let Some(earlier) = candidate
                && ends[earlier] <= *end
            {
                candidate = outer[earlier];
            }
            outer.push(candidate);
        }
        Self { ends, outer }
    }

    /// Every one of the first `upper` extents that ends at or after `end`,
    /// latest start first.
    pub(super) fn reaching(&self, upper: usize, end: u32) -> impl Iterator<Item = usize> {
        let mut candidate = upper.checked_sub(1);
        std::iter::from_fn(move || {
            while let Some(at) = candidate {
                // Everything skipped ends no later than this extent does.
                if self.ends[at] < end {
                    candidate = self.outer[at];
                } else {
                    candidate = at.checked_sub(1);
                    return Some(at);
                }
            }
            None
        })
    }
}

#[cfg(test)]
mod tests {
    use super::CoveringExtents;

    #[test]
    fn finds_exactly_the_extents_a_scan_finds() {
        // Nested, overlapping, empty and repeated extents alike.
        let mut state = 7_u32;
        let ends = (0..200_u32)
            .map(|at| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                at + (state >> 16) % 40
            })
            .collect::<Vec<_>>();
        let index = CoveringExtents::new(ends.clone());
        for upper in 0..=ends.len() {
            for end in 0..250 {
                let scanned = (0..upper).rev().filter(|at| ends[*at] >= end);
                assert!(index.reaching(upper, end).eq(scanned), "{upper} {end}");
            }
        }
    }
}
