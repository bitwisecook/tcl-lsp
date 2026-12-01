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

use super::*;

#[test]
fn empty_is_none() {
    assert_eq!(evaluate_auto_path_expr("   ", None), None);
}

// Slash-form path arithmetic.
//
// Pure string math, so the Windows shapes are exercised on any host — the
// evaluator has no `cfg(windows)` branch to skip.

#[test]
fn dirname_join_normalise_are_root_aware() {
    // POSIX, unchanged.
    assert_eq!(path_dirname("/a/b/c"), "/a/b");
    assert_eq!(path_dirname("/a"), "/");
    assert_eq!(path_dirname("/"), "/");
    // A rootless single component: `.`, exactly as tclsh 8.6.16 / 9.0.4
    // answer `file dirname a`.  Returning the empty string instead would
    // have to be rescued by absolutising against the process's own working
    // directory, which is not something a language server may assume.
    assert_eq!(path_dirname("a"), ".");
    assert_eq!(path_join(&["/a/b".into(), "..".into()]), "/a/b/..");
    assert_eq!(path_join(&["/a".into(), "/b".into()]), "/b");
    assert_eq!(normpath("/a/b/../c"), "/a/c");
    assert_eq!(normpath("/a/./b"), "/a/b");
    // `..` cannot climb out of the POSIX root.
    assert_eq!(normpath("/a/../.."), "/");

    // Windows drive.  `file dirname C:/x` is `C:/`, never the
    // drive-*relative* `C:`.
    assert_eq!(path_dirname("C:/x/y"), "C:/x");
    assert_eq!(path_dirname("C:/x"), "C:/");
    assert_eq!(path_dirname("C:/"), "C:/");
    assert_eq!(path_join(&["C:/a".into(), "b".into()]), "C:/a/b");
    assert_eq!(path_join(&["/a".into(), "C:/b".into()]), "C:/b");
    assert_eq!(normpath("C:/a/../b"), "C:/b");
    assert_eq!(normpath("C:/a/../.."), "C:/");

    // UNC: the root spans host *and* share, and `..` stops there.
    assert_eq!(path_dirname("//server/share/dir"), "//server/share");
    assert_eq!(path_dirname("//server/share"), "//server/share");
    assert_eq!(
        path_join(&["//server/share".into(), "d".into()]),
        "//server/share/d"
    );
    assert_eq!(normpath("//server/share/a/../b"), "//server/share/b");
    assert_eq!(normpath("//server/share/a/../.."), "//server/share");
}

/// `filename(n)`: on Windows a leading `/` is *volumerelative*, not
/// absolute, so joining it onto a volume-rooted path keeps the volume.
#[test]
fn join_treats_a_leading_slash_as_volume_relative() {
    assert_eq!(path_join(&["C:/a/b".into(), "/x".into()]), "C:/x");
    assert_eq!(
        path_join(&["//server/share/a".into(), "/x".into()]),
        "//server/share/x",
    );
    // Between two POSIX paths the ordinary "absolute component wins" rule
    // still applies.
    assert_eq!(path_join(&["/a/b".into(), "/x".into()]), "/x");
}

#[test]
fn native_windows_separators_become_slash_form() {
    assert_eq!(to_tcl_slash_form("C:\\repo\\user.tcl"), "C:/repo/user.tcl");
    assert_eq!(
        to_tcl_slash_form("\\\\server\\share\\lib"),
        "//server/share/lib",
    );
    // TN: on POSIX a backslash is an ordinary filename character and must
    // survive untouched.
    assert_eq!(to_tcl_slash_form("/tmp/a\\b"), "/tmp/a\\b");
    assert_eq!(to_tcl_slash_form("/proj/lib"), "/proj/lib");
}
