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

//! The files both runtimes copy, rename, delete and date with `file` (#3650).
//! Windows refuses to open a directory or a read-only file for writing, so
//! each step meets one of each. The answers are those of tclsh 8.4.20 to 9.1.0.
//! The paths are relative: both runtimes read paths as Unix does.

use std::path::Path;

const RENAME_AND_COPY: &str = r#"
set out {}
foreach script {
    {file mtime tree/a 1000000001} {file mtime tree/a}
    {file mtime tree/sub 1000000002} {file mtime tree 1000000000}
    {file copy tree/a a} {file mtime a} {file copy tree/a a}
    {file copy tree copy} {file mtime copy} {file mtime copy/sub} {file mtime copy/a}
    {file copy tree copy} {file mtime copy/tree} {file isdirectory copy/tree/sub/empty}
    {file copy -force b a} {file size a}
    {file rename tree/a moved} {file exists tree/a} {file mtime moved}
    {file rename b moved} {file rename -force b moved} {file size moved}
    {file rename copy renamed} {file exists copy} {file size renamed/tree/sub/b}
    {file rename tree renamed/inner} {file isdirectory renamed/inner/sub/empty}
} {
    lappend out "$script: [catch $script answer] $answer"
}
join $out \n
"#;

const RENAMED_AND_COPIED: &str = r#"file mtime tree/a 1000000001: 0 1000000001
file mtime tree/a: 0 1000000001
file mtime tree/sub 1000000002: 0 1000000002
file mtime tree 1000000000: 0 1000000000
file copy tree/a a: 0 
file mtime a: 0 1000000001
file copy tree/a a: 1 error copying "tree/a" to "a": file already exists
file copy tree copy: 0 
file mtime copy: 0 1000000000
file mtime copy/sub: 0 1000000002
file mtime copy/a: 0 1000000001
file copy tree copy: 0 
file mtime copy/tree: 0 1000000000
file isdirectory copy/tree/sub/empty: 0 1
file copy -force b a: 0 
file size a: 0 2
file rename tree/a moved: 0 
file exists tree/a: 0 0
file mtime moved: 0 1000000001
file rename b moved: 1 error renaming "b" to "moved": file already exists
file rename -force b moved: 0 
file size moved: 0 2
file rename copy renamed: 0 
file exists copy: 0 0
file size renamed/tree/sub/b: 0 2
file rename tree renamed/inner: 0 
file isdirectory renamed/inner/sub/empty: 0 1"#;

const DELETE: &str = r#"
set out {}
foreach script {
    {file delete renamed} {file delete read-only} {file exists read-only}
    {file delete -force renamed a moved absent} {glob -nocomplain *}
} {
    lappend out "$script: [catch $script answer] $answer"
}
join $out \n
"#;

const DELETED: &str = r#"file delete renamed: 1 error deleting "renamed": directory not empty
file delete read-only: 0 
file exists read-only: 0 0
file delete -force renamed a moved absent: 0 
glob -nocomplain *: 0 "#;

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).expect("writes a file");
}

fn is_read_only(path: &Path) -> bool {
    std::fs::metadata(path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .permissions()
        .readonly()
}

fn make_read_only(path: &Path) {
    let mut permissions = std::fs::metadata(path)
        .expect("the file exists")
        .permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(path, permissions).expect("makes a file read-only");
}

/// Run the steps of the release `name` in a directory of their own through `evaluate`, which gives a
/// script's result, evaluated with that directory as the current one.
pub fn check(name: &str, evaluate: impl Fn(&Path, &str) -> String) {
    let root = std::env::temp_dir().join(format!(
        "{}-file-commands-{}-{name}",
        env!("CARGO_PKG_NAME"),
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("tree/sub/empty")).expect("creates the tree");
    write(&root.join("tree/a"), "first");
    write(&root.join("tree/sub/b"), "b\n");
    write(&root.join("b"), "b\n");
    write(&root.join("read-only"), "");
    make_read_only(&root.join("tree/a"));
    make_read_only(&root.join("read-only"));

    let already = if name.starts_with('9') {
        ""
    } else {
        "already "
    };
    assert_eq!(
        evaluate(&root, RENAME_AND_COPY),
        RENAMED_AND_COPIED.replace("already ", already),
        "{name}"
    );
    assert!(is_read_only(&root.join("renamed/a")), "{name}: the copy");
    assert!(
        !is_read_only(&root.join("moved")),
        "{name}: the replaced file"
    );
    assert_eq!(evaluate(&root, DELETE), DELETED, "{name}");
    std::fs::remove_dir(&root).expect("nothing is left");
}
