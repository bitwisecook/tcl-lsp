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

//! Release-specific ensemble table tests.

use super::*;

/// `info` and `file` are `TclMakeEnsemble` commands, so both the
/// prefix scan and the miss message belong to `tcl_cmd_core::ensemble`, so the
/// miss carries the full `must be` clause.
///
/// tclsh 9.0.4:
///   info {}   -> unknown or ambiguous subcommand "": must be args, body,
///                class, cmdcount, cmdtype, commands, complete, constant,
///                consts, coroutine, default, errorstack, exists, frame,
///                functions, globals, hostname, level, library, loaded,
///                locals, nameofexecutable, object, patchlevel, procs, script,
///                sharedlibextension, tclversion, or vars
///   info e /  -> unknown or ambiguous subcommand "e": must be <same>
///   info ex x -> 0        (a unique prefix still resolves)
///   file {}   -> unknown or ambiguous subcommand "": must be atime,
///                attributes, channels, copy, delete, dirname, executable,
///                exists, extension, home, isdirectory, isfile, join, link,
///                lstat, mkdir, mtime, nativename, normalize, owned, pathtype,
///                readable, readlink, rename, rootname, separator, size,
///                split, stat, system, tail, tempdir, tempfile, tildeexpand,
///                type, volumes, or writable
///   file e /  -> unknown or ambiguous subcommand "e": must be <same>
///   file ex / -> unknown or ambiguous subcommand "ex": must be <same>
///                (exists/executable/extension all start with `ex`)
#[test]
fn info_and_file_ensemble_misses_carry_the_full_option_list() {
    crate::install_surfaces();
    let msg = |src: &str| {
        let (ok, result, _) = run(src);
        assert!(!ok, "expected an error for {src}, got ok");
        result
    };
    assert_eq!(
        msg("info \"\""),
        format!("unknown or ambiguous subcommand \"\": {INFO_MUST}")
    );
    assert_eq!(
        msg("info e x"),
        format!("unknown or ambiguous subcommand \"e\": {INFO_MUST}")
    );
    assert_eq!(run("set x 1; info ex x").1, "1");
    assert_eq!(
        msg("file \"\""),
        format!("unknown or ambiguous subcommand \"\": {FILE_MUST}")
    );
    assert_eq!(
        msg("file e /"),
        format!("unknown or ambiguous subcommand \"e\": {FILE_MUST}")
    );
    assert_eq!(
        msg("file ex /"),
        format!("unknown or ambiguous subcommand \"ex\": {FILE_MUST}")
    );
}

/// `file`'s table is the *selected release's* surface,
/// not a pinned Tcl 9 list. `home`, `tempdir` and `tildeexpand` arrive in 9.0,
/// and their presence changes the verdict for words that have nothing to do
/// with them — `file te` is a unique prefix of `tempfile` under 8.6 and
/// ambiguous under 9.0. The names and their gates come from the registry
/// through the one environment ingress seam, as the WASM runtime's `file`
/// already did.
///
/// tclsh8.6.16:
///   catch {file te x} m -> 0, a channel   (tempfile)
///   catch {file h} m    -> 1 unknown or ambiguous subcommand "h": must be
///                          … tail, tempfile, type, volumes, or writable
/// tclsh9.0.4:
///   catch {file te x} m -> 1 unknown or ambiguous subcommand "te": must be
///                          … tempdir, tempfile, tildeexpand, …
///   catch {file h} m    -> 0 /root        (home)
///
/// UNIMPLEMENTED: the VM does not implement `tempfile`, so a word that
/// resolves to it still lands on the unknown-subcommand arm — under the
/// *canonical* name, which is exactly what shows the resolution happened, and
/// with the release's own enumeration. `home` answers as tclsh does.
#[test]
fn file_subcommand_table_follows_the_emulated_release() {
    const FILE_MUST_86: &str = "must be atime, attributes, channels, copy, delete, dirname, \
                                executable, exists, extension, isdirectory, isfile, join, \
                                link, lstat, mkdir, mtime, nativename, normalize, owned, \
                                pathtype, readable, readlink, rename, rootname, separator, \
                                size, split, stat, system, tail, tempfile, type, volumes, \
                                or writable";
    crate::install_surfaces();

    // 8.6: `te` is unique (no `tempdir`), so it resolves to `tempfile`; `h`
    // matches nothing, and the enumeration has no 9.0 names in it.
    let (ok, msg, _) = run_for_version("file te x", tcl_dialect::TclVersion::V8_6);
    assert!(!ok);
    assert_eq!(
        msg,
        format!("unknown or ambiguous subcommand \"tempfile\": {FILE_MUST_86}")
    );
    let (ok, msg, _) = run_for_version("file h", tcl_dialect::TclVersion::V8_6);
    assert!(!ok);
    assert_eq!(
        msg,
        format!("unknown or ambiguous subcommand \"h\": {FILE_MUST_86}")
    );

    // 9.0: `tempdir` makes `te` ambiguous, and `h` now resolves to `home`.
    let (ok, msg, _) = run_for_version("file te x", tcl_dialect::TclVersion::V9_0);
    assert!(!ok);
    assert_eq!(
        msg,
        format!("unknown or ambiguous subcommand \"te\": {FILE_MUST}")
    );
    let (ok, msg, _) = run_for_version("file h", tcl_dialect::TclVersion::V9_0);
    assert!(ok, "{msg}");
    let home = std::env::var("HOME").expect("the test process has a HOME");
    assert_eq!(msg, home.trim_end_matches('/'));

    // A prefix that is unique in both releases still resolves in both.
    assert_eq!(
        run_for_version("file ext /a.b", tcl_dialect::TclVersion::V8_6).1,
        ".b"
    );
    assert_eq!(
        run_for_version("file ext /a.b", tcl_dialect::TclVersion::V9_0).1,
        ".b"
    );
}

/// The rest of the class: every `TclMakeEnsemble`
/// table this engine resolves against is a *release* fact, and the VM is
/// release-selectable. A 9-only name must not dispatch under an earlier pin,
/// and — the half that hides — must not change the prefix verdict for a word
/// that has nothing to do with it.
///
/// tclsh8.6.16 / tclsh9.0.4:
///   dict g {a 1} a     -> 1                    / ambiguous (getdef, getwithdefault)
///   string in abc 1    -> b                    / ambiguous (index, insert)
///   info cm            -> the cmdcount         / ambiguous (cmdcount, cmdtype)
///   info cmdtype set   -> unknown "cmdtype"    / native
///   array f x          -> unknown "f"          / `array for`'s own arity error
#[test]
fn ensemble_tables_follow_the_emulated_release() {
    crate::install_surfaces();
    let v86 = tcl_dialect::TclVersion::V8_6;
    let v90 = tcl_dialect::TclVersion::V9_0;

    // dict: `getdef`/`getwithdefault` are TIP 342 (Tcl 9).
    assert_eq!(run_for_version("dict g {a 1} a", v86).1, "1");
    let (ok, msg, _) = run_for_version("dict g {a 1} a", v90);
    assert!(!ok);
    assert!(
        msg.contains("get, getdef, getwithdefault,"),
        "9.0 must advertise both spellings: {msg}"
    );

    // string: `insert` is Tcl 9.
    assert_eq!(run_for_version("string in abc 1", v86).1, "b");
    let (ok, msg, _) = run_for_version("string in abc 1", v90);
    assert!(!ok);
    assert!(msg.contains("index, insert, is,"), "{msg}");

    // info: `cmdtype` is Tcl 9. The exact-name row shows that a resolution
    // miss must report rather than fall through — the dispatch arms match on
    // the canonical name, so `info cmdtype` would otherwise still run.
    // UNIMPLEMENTED: the VM has no `info cmdcount`, so the *resolved* word is
    // what the miss quotes — which is exactly the evidence that `cm` resolved
    // uniquely under 8.6 and did not under 9.0.
    let (ok, msg, _) = run_for_version("info cm", v86);
    assert!(!ok);
    assert!(
        msg.starts_with("unknown or ambiguous subcommand \"cmdcount\""),
        "8.6 must resolve `cm` to cmdcount: {msg}"
    );
    let (ok, msg, _) = run_for_version("info cmdtype set", v86);
    assert!(!ok);
    assert!(
        msg.starts_with("unknown or ambiguous subcommand \"cmdtype\": must be args, body, class,"),
        "{msg}"
    );
    let (ok, msg, _) = run_for_version("info cm", v90);
    assert!(!ok);
    assert!(
        msg.starts_with("unknown or ambiguous subcommand \"cm\""),
        "9.0 must leave `cm` ambiguous: {msg}"
    );
    assert!(msg.contains("cmdcount, cmdtype,"), "{msg}");

    // array: `for` is Tcl 9 (so is `default`, which this engine does not
    // dispatch). UNIMPLEMENTED: the enumeration is this engine's own
    // dispatched set, shorter than tclsh's, on both releases.
    let (ok, msg, _) = run_for_version("array f x", v86);
    assert!(!ok);
    assert!(
        msg.starts_with("unknown or ambiguous subcommand \"f\""),
        "{msg}"
    );
    assert!(!msg.contains("for"), "8.6 must not advertise for: {msg}");
    let (ok, msg, _) = run_for_version("array f x", v90);
    assert!(!ok);
    assert!(msg.contains("wrong # args"), "9.0 resolves `for`: {msg}");
}

/// The same rule below 8.6: `binary encode`/`decode` (TIP 317) arrive in 8.6
/// and `encoding dirs` in 8.5.
///
/// tclsh8.5.19: binary d base64 QQ== -> bad option "d": must be format or scan
/// tclsh8.6.16: binary d base64 QQ== -> A
/// tclsh8.4.20: encoding d           -> bad option "d": must be convertfrom,
///                                      convertto, names, or system
/// tclsh8.5.19: encoding d           -> the encoding directory list
///
/// Below 8.6 the sentence is C's pre-ensemble `Tcl_GetIndexFromObj` wording.
#[test]
fn binary_and_encoding_tables_follow_the_emulated_release() {
    crate::install_surfaces();
    let v84 = tcl_dialect::TclVersion::V8_4;
    let v85 = tcl_dialect::TclVersion::V8_5;
    let v86 = tcl_dialect::TclVersion::V8_6;

    let (ok, msg, _) = run_for_version("binary d base64 QQ==", v85);
    assert!(!ok);
    assert_eq!(msg, "bad option \"d\": must be format or scan");
    assert_eq!(run_for_version("binary d base64 QQ==", v86).1, "A");

    let (ok, msg, _) = run_for_version("encoding d", v84);
    assert!(!ok);
    assert_eq!(
        msg,
        "bad option \"d\": must be convertfrom, convertto, names, or system"
    );
    assert!(
        run_for_version("encoding d", v85).0,
        "`dirs` exists from 8.5"
    );
}
