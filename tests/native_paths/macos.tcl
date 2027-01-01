# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

source [file join [file dirname [info script]] harness.tcl]

foreach name {platform os byteOrder wordSize pointerSize pathSeparator} {
    t tcl_platform($name) [list set tcl_platform($name)]
}
t os-version {regexp {^\d+\.\d+\.\d+$} $tcl_platform(osVersion)}
t machine {expr {$tcl_platform(machine) in {arm64 x86_64}}}
t shared-library {info sharedlibextension}
t encodings {list [encoding system] [encoding user]}

file mkdir w/Dir/Sub/Deep "w/With Space" w/x.d
touch w/Dir/File.Txt w/Dir/.dot w/Dir/b.TXT w/Dir/Sub/f w/a~
cd w
set base [pwd]
# 1 on the usual disk, which takes `dir` for `Dir`, and 0 on a case-sensitive one.
t disk-ignores-case {file exists dir}

t cd-case {cd dir; set r [pwd]; cd $base; set r}
t cd-none {cd nodir}
t cd-file {cd Dir/File.Txt}
foreach {name path} {
    case dir/file.TXT case-directory DIR/SUB case-none dir/none/X exact Dir/File.Txt
    parent DIR/sub/../FILE.txt dot dir/.DOT root / root-parent /../a tmp /tmp tmp-below /tmp/none/x
    var /var/none etc /etc/hosts slashes dir//sub/ users /users library /library/none empty {}
} {
    t normalize-$name [list file normalize $path]
}

t link-make {file link L Dir; file link LL L; file link LF Dir/File.Txt; exec ln -s Loop Loop; exec ln -s none Dead; lsort [glob -types l *]}
foreach path {
    L L/ L/File.Txt L/file.txt LL/Sub LL LF l l/sub L/.. L/../x.d L/Sub/.. L/Sub/../.. LL/../a~
    L/none L/none/.. L/./Sub Loop Loop/x Dead Dead/x
} {
    t normalize-link-$path [list file normalize $path]
}
t link-type {list [file type L] [file type LF] [file type L/File.Txt] [file readlink LL] [file readlink LF]}
t link-stat {file stat L s; file lstat L l; list $s(type) $l(type)}
t link-cd {cd L/Sub; set r [pwd]; cd ..; lappend r [pwd]; cd $base; set r}
t link-glob {list [lsort [glob L/*]] [lsort [glob -tails -directory LL *]]}
t link-copy {file copy L L2; file type L2}
t link-delete {file delete -force L2; list [file exists L2] [file exists Dir/File.Txt]}

t identity-inode {file stat Dir/File.Txt a; file stat dir/file.txt b; expr {$a(ino) == $b(ino) && $a(dev) == $b(dev)}}
t identity-tail {list [file tail dir/FILE.txt] [file exists dir/FILE.txt] [file isfile DIR/FILE.TXT]}
t rename-case {file rename Dir/b.TXT Dir/B.txt; lsort [glob -tails -directory Dir {[bB]*}]}
t rename-directory-case {file mkdir Re; file rename Re re; lsort [glob {[rR]e}]}
t copy-onto-itself {file copy Dir/File.Txt Dir/file.txt}
t copy-onto-itself-force {file copy -force Dir/File.Txt dir/FILE.TXT; file exists Dir/File.Txt}
t rename-into-itself {file rename Dir dir/Sub}
t mkdir-case {file mkdir DIR/SUB/New; lsort [glob -tails -directory Dir/Sub *]}
t delete-case {touch Dir/Gone; file delete dir/GONE; file exists Dir/Gone}

foreach {name arguments} {
    wild {-directory Dir *.txt} wild-case {-directory dir *.TXT} literal {DIR/file.txt}
    literal-dir {-directory Dir FILE.TXT} wild-dir {d*/f*} wild-dir-case {D*/S*} braces {{{dir,with*}/*}}
    range {{[d]*}} range-two {{dir/[fb]*}} hidden {-directory dir .*} path {-path dir/f *}
    path-case {-path DIR/F *} types {-types d *} types-d-case {-types d D*} types-f {-types f dir/F*} join {-join dir s*}
    none {none*} dots {..} parent {../w/d*} tails {-tails -directory Dir f*} tails-path {-tails -path dir/F *}
    question {dir/?ile.txt} escaped {{\d*}} root {/Library} root-wild {/librar*} root-case {/library}
} {
    t glob-$name "lsort \[glob $arguments\]"
}

set composed \u00e9.txt
set decomposed e\u0301.txt
t unicode-write {touch $composed; list [file exists $composed] [file exists $decomposed]}
t unicode-glob {lmap name [glob *.txt] {string equal $name $composed}}
t unicode-glob-literal {list [llength [glob -nocomplain $composed]] [llength [glob -nocomplain $decomposed]]}
t unicode-normalize {list [string equal [file normalize $composed] $base/$composed] [string equal [file normalize $decomposed] $base/$decomposed]}
t unicode-decomposed {file delete $composed; touch $decomposed; lmap name [glob *.txt] {string equal $name $decomposed}}

t attributes-names {lsort [dict keys [file attributes Dir/File.Txt]]}
t attributes-permissions {file attributes Dir/File.Txt -permissions 0o640; file attributes Dir/File.Txt -permissions}
t attributes-readonly {
    file attributes Dir/File.Txt -readonly 1
    set r [list [file attributes Dir/File.Txt -readonly] [file writable Dir/File.Txt]]
    file attributes Dir/File.Txt -readonly 0
    set r
}
t attributes-hidden {
    touch Dir/Hid; file attributes Dir/Hid -hidden 1
    list [file attributes Dir/Hid -hidden] [glob -tails -directory Dir -types hidden *]
}
t attributes-type {file attributes Dir/File.Txt -creator ABCD -type TEXT; list [file attributes Dir/File.Txt -creator] [file attributes Dir/File.Txt -type]}
t attributes-directory {list [lsort [dict keys [file attributes Dir]]] [file attributes Dir -hidden]}
t attributes-directory-type {file attributes Dir -type}
t attributes-directory-hidden {
    file mkdir HidDir; file attributes HidDir -hidden 1
    list [file attributes HidDir -hidden] [glob -types hidden *] [glob -types {hidden d} H*]
}
t attributes-hidden-off {file attributes Dir/Hid -hidden 0; list [file attributes Dir/Hid -hidden] [glob -tails -directory Dir -types hidden *]}
t attributes-type-short {
    touch Dir/Short; set r [list [file attributes Dir/Short -type]]
    file attributes Dir/Short -type \u00e9\u2020; lappend r [file attributes Dir/Short -type]
    file attributes Dir/Short -type {}; lappend r [file attributes Dir/Short -type]
}
t attributes-type-long {file attributes Dir/File.Txt -type LONGER}
t attributes-type-copy {file copy Dir/File.Txt Typed; set r [file attributes Typed -type]; file delete Typed; set r}
t attributes-type-link {list [file attributes L/File.Txt -type] [file attributes L -hidden]}
t attributes-rsrclength {
    touch Fork; set r [file attributes Fork -rsrclength]
    set f [open Fork/..namedfork/rsrc w]; puts -nonewline $f 12345; close $f
    lappend r [file attributes Fork -rsrclength] [catch {file attributes Fork -rsrclength 3} m] $m
    file attributes Fork -rsrclength 5; file attributes Fork -rsrclength 0
    lappend r [file attributes Fork -rsrclength]
}
t attributes-value {file attributes Dir/File.Txt -readonly maybe}
t attributes-none {file attributes Dir/none -hidden 1}
t glob-finder-type {list [lsort [glob -tails -directory Dir -types TEXT *]] [glob -tails -directory Dir -types {{macintosh creator ABCD}} *] [glob -nocomplain -types {TEXT d} *]}
t glob-finder-wrong {glob -directory Dir -types {{macintosh type LONGER}} *}
t glob-immutable {
    touch Fixed; file attributes Fixed -readonly 1
    set r [list [glob -types readonly F*] [catch {file delete Fixed} m] $m]
    file attributes Fixed -readonly 0; file delete Fixed
    set r
}
t system {file system Dir}
t volumes {file volumes}
t home {list [string equal [file home] $env(HOME)] [string equal [file tildeexpand ~/a] $env(HOME)/a]}
t temporary {set f [file tempfile n $base/tt.x]; close $f; string match $base/tt*.x $n}
t source {set f [open s.tcl w]; puts $f {set ::where [info script]}; close $f; source S.TCL; set where}

set f [open words.tcl w]; puts $f {puts [list {*}$argv]}; close $f
t exec-words {exec {*}$me words.tcl "a b" {} "c\"d" e\\ \u00e9}
t exec-search {exec echo hello}
t exec-none {exec nosuchprogram}
t exec-status {catch {exec sh -c {exit 3}}; lreplace $errorCode 1 1 PID}
t exec-pipe {set f [open |sort r+]; puts $f b; puts $f a; close $f write; set r [read $f]; close $f; set r}

# From here on with the library of Tcl 9.1, if TCL_LIBRARY names one.
if {[info commands auto_execok] ne "" || [info exists auto_index(auto_execok)]} {
    foreach word {ls sh nope Dir ./none {}} {
        t execok-$word [list auto_execok $word]
    }
}
cd ..
t delete {file delete -force w; file exists w}
