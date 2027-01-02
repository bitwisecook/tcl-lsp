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

// The Tcl procedures below are not under that licence. They are copied from
// `library/{parray,readfile,writefile,foreachline}.tcl` of Tcl 8.4.20, 8.5.19
// and 9.0.5, under the terms in `licences/tcl-8.4.20.terms`,
// `licences/tcl-8.5.19.terms` and `licences/tcl-9.0.5.terms`:
// Copyright (c) 1991-1993 The Regents of the University of California.
// Copyright (c) 1994 Sun Microsystems, Inc.
// Copyright (c) 2023 Donal K Fellows.

//! The procedures of Tcl's script library that a runtime defines on their first
//! call without a library on disk, spelled as the library spells them (`info
//! body` shows it).

use tcl_dialect::TclVersion;

/// `parray` as 8.4 defines it.
const PARRAY_8_4: &str = r#"proc parray {a {pattern *}} {
    upvar 1 $a array
    if {![array exists array]} {
	error "\"$a\" isn't an array"
    }
    set maxl 0
    foreach name [lsort [array names array $pattern]] {
	if {[string length $name] > $maxl} {
	    set maxl [string length $name]
	}
    }
    set maxl [expr {$maxl + [string length $a] + 2}]
    foreach name [lsort [array names array $pattern]] {
	set nameString [format %s(%s) $a $name]
	puts stdout [format "%-*s = %s" $maxl $nameString $array($name)]
    }
}"#;

/// `parray`, as 8.5 and later define it.
const PARRAY: &str = r#"proc parray {a {pattern *}} {
    upvar 1 $a array
    if {![array exists array]} {
	return -code error "\"$a\" isn't an array"
    }
    set maxl 0
    set names [lsort [array names array $pattern]]
    foreach name $names {
	if {[string length $name] > $maxl} {
	    set maxl [string length $name]
	}
    }
    set maxl [expr {$maxl + [string length $a] + 2}]
    foreach name $names {
	set nameString [format %s(%s) $a $name]
	puts stdout [format "%-*s = %s" $maxl $nameString $array($name)]
    }
}"#;

/// `readFile` (9.0).
const READ_FILE: &str = r#"proc readFile {filename {mode text}} {
    # Parse the arguments
    set MODES {binary text}
    set ERR [list -level 1 -errorcode [list TCL LOOKUP MODE $mode]]
    set mode [tcl::prefix match -message "mode" -error $ERR $MODES $mode]

    # Read the file
    set f [open $filename [dict get {text r binary rb} $mode]]
    try {
	return [read $f]
    } finally {
	close $f
    }
}"#;

/// `writeFile` (9.0).
const WRITE_FILE: &str = r#"proc writeFile {args} {
    # Parse the arguments
    switch [llength $args] {
	2 {
	    lassign $args filename data
	    set mode text
	}
	3 {
	    lassign $args filename mode data
	    set MODES {binary text}
	    set ERR [list -level 1 -errorcode [list TCL LOOKUP MODE $mode]]
	    set mode [tcl::prefix match -message "mode" -error $ERR $MODES $mode]
	}
	default {
	    set COMMAND [lindex [info level 0] 0]
	    return -code error -errorcode {TCL WRONGARGS} \
		"wrong # args: should be \"$COMMAND filename ?mode? data\""
	}
    }

    # Write the file
    set f [open $filename [dict get {text w binary wb} $mode]]
    try {
	puts -nonewline $f $data
    } finally {
	close $f
    }
}"#;

/// `foreachLine` (9.0).
const FOREACH_LINE: &str = r#"proc foreachLine {varName filename body} {
    upvar 1 $varName line
    set f [open $filename "r"]
    try {
	while {[gets $f line] >= 0} {
	    uplevel 1 $body
	}
    } on return {msg opt} {
	dict incr opt -level
	return -options $opt $msg
    } finally {
	close $f
    }
}"#;

/// Each procedure `version`'s library has, with the script that defines it.
pub fn procs(version: TclVersion) -> impl Iterator<Item = (&'static str, &'static str)> {
    let parray = if version >= TclVersion::V8_5 {
        PARRAY
    } else {
        PARRAY_8_4
    };
    [
        ("parray", TclVersion::V8_4, parray),
        ("readFile", TclVersion::V9_0, READ_FILE),
        ("writeFile", TclVersion::V9_0, WRITE_FILE),
        ("foreachLine", TclVersion::V9_0, FOREACH_LINE),
    ]
    .into_iter()
    .filter(move |&(_, since, _)| version >= since)
    .map(|(name, _, source)| (name, source))
}

/// The script that makes good the entry of `version`'s `tclIndex` for the
/// global command `name`, where that needs no library file: each of [`procs`],
/// and 8.6's import of `timerate`, which 9.0 has built in.
#[must_use]
pub fn load_script(version: TclVersion, name: &str) -> Option<String> {
    if name == "timerate" && version == TclVersion::V8_6 {
        return Some(
            "namespace eval :: {namespace import ::tcl::unsupported::timerate}".to_owned(),
        );
    }
    procs(version)
        .find(|(known, _)| *known == name)
        .map(|(_, source)| format!("namespace eval :: {{{source}}}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_release_loads_its_own_commands() {
        let loads = |version| {
            ["parray", "timerate", "readFile", "writeFile", "foreachLine"]
                .map(|name| load_script(version, name).is_some())
        };
        assert_eq!(loads(TclVersion::V8_5), [true, false, false, false, false]);
        assert_eq!(loads(TclVersion::V8_6), [true, true, false, false, false]);
        assert_eq!(loads(TclVersion::V9_0), [true, false, true, true, true]);
    }
}
