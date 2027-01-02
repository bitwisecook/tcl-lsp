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
t shared-library {info sharedlibextension}
t separator {file separator}
t encodings {list [encoding system] [encoding user]}
t env-case {
    set env(TclVmTest) 1
    list [info exists env(TCLVMTEST)] [info exists env(path)] [info exists env(PATH)]
}

file mkdir w/Dir/Sub/Deep "w/With Space" w/x.d
touch w/Dir/File.Txt w/Dir/.dot w/Dir/b.TXT w/Dir/run.exe w/a~ w/Dir/Sub/f
cd w
set base [pwd]
set drive [string range $base 0 1]
set rest [string range $base 2 end]

t cd-case {cd dir; set r [pwd]; cd ..; list $r [pwd]}
t cd-backslash {cd Dir\\Sub; set r [pwd]; cd ..\\..; set r}
t cd-drive {cd $drive; set r [pwd]; cd /; lappend r [string equal [pwd] $drive/]; cd $base; set r}
t cd-volume {cd $rest; pwd}
t cd-none {cd nodir}
t cd-file {cd Dir/File.Txt}
t normalize-case {file normalize dir/file.TXT}
t normalize-drive {file normalize [string tolower $drive]$rest\\DIR\\sub\\none\\X}
t normalize-parent {file normalize DIR/sub/../FILE.txt}
t normalize-dot {file normalize dir/.DOT}
t exists {
    list [file exists dir/FILE.txt] [file exists DIR\\SUB] [file isdirectory $drive] \
        [file isdirectory $drive/] [file isdirectory /] [file exists nul]
}
foreach {name path} {
    drive C:/a/b relative C:a/b volume /a/b share //host/share/a/b plain a/b
    back a\\b up ../a device nul long //?/C:/a tilde ~/a colon a:b dots a/./../b
} {
    foreach operation {pathtype split dirname tail extension rootname nativename} {
        t $operation-$name [list file $operation $path]
    }
}
t join {list [file join a C:/b] [file join C: b] [file join C:/ b] [file join a /b] [file join //h/s b]}

foreach {name arguments} {
    case {-directory dir *.txt} literal {DIR/file.txt} literal-dir {-directory Dir FILE.TXT}
    back {{dir\\*}} escaped {{dir\*}} wild-dir {*/*} wild-both {D*/S*} braces {{{dir,with*}/*}}
    range {{[d]*}} hidden {-directory dir .*} path {-path dir/f *} path-back {-path {dir\f} *}
    types {-types d *} types-x {-types x dir/*} join {-join dir *} sub {-directory dir su*/}
    none {none*} dots {..} parent {../w/D*} slashes {d*//S*} question {dir/?.txt}
    class {{dir/[A-C]*}} tilde {*~} space {"With Sp*"} dot {*.*} empty {{}}
    tails {-tails -directory Dir *} tails-path {-tails -path dir/F *}
} {
    t glob-$name "lsort \[glob $arguments\]"
}
t glob-absolute {lsort [glob $base/*]}
t glob-volume {lsort [glob $rest/d*]}
t glob-drive {lsort [glob ${drive}*]}
t glob-drive-dir {lsort [glob ${drive}dir/*]}
t glob-drive-path {lsort [glob -directory $drive dir/*]}

t type {list [file type Dir] [file type Dir/File.Txt] [file type $drive/]}
t attributes {file attributes Dir/File.Txt}
t attributes-long {file attributes dir/file.txt -longname}
t attributes-wrong {file attributes Dir/File.Txt -permissions}
t attributes-readonly {
    file attributes Dir/File.Txt -readonly 1
    set r [list [file attributes Dir/File.Txt -readonly] [file writable Dir/File.Txt]]
    file attributes Dir/File.Txt -readonly 0
    set r
}
t copy-backslash {file copy {Dir\File.Txt} {Dir\Copy.txt}; lsort [glob -tails -directory Dir C*]}
t copy-directory {file copy Dir Dir2; lsort [glob -tails -directory Dir2 *]}
t delete-case {file delete {DIR2\copy.TXT}; file exists Dir2/Copy.txt}
t mkdir-drive {file mkdir $drive/ $drive$rest/New/Deep; file isdirectory New/Deep}
t stat {file stat Dir/File.Txt s; list $s(type) $s(nlink) [format %o [expr {$s(mode) & 0o777}]]}
t executable {list [file executable Dir/File.Txt] [file executable Dir] [file executable Dir/run.exe]}
t open-none {open none/x}
t open-directory {open Dir}
t open-wrong {open {a<b} w}
t open-device {set f [open nul w]; puts $f x; close $f}
t source {
    set f [open s.tcl w]; puts $f {set ::where [info script]}; close $f
    source [file nativename $base/s.tcl]; set where
}
t line-ends {set f [open e w]; puts $f a; close $f; file size e}
t hard-link {file link -hard Hard Dir/File.Txt; list [file type Hard] [file exists Hard]}
t hard-link-count {file stat Hard s; set s(nlink)}
t delete-inside {file mkdir In/a; cd In; set r [catch {file delete -force ../In}]; cd $base; list $r [file exists In]}

set long $base/long
foreach part {1 2 3 4} {append long /$part[string repeat x 90]}
set longest [string repeat n 255]
t long-mkdir {file mkdir $long; list [expr {[string length $long] > 360}] [file isdirectory $long]}
t long-write {set f [open $long/file.txt w]; puts $f hello; close $f; file size $long/file.txt}
t long-read {set f [open $long/file.txt]; set r [read $f]; close $f; set r}
t long-exists {list [file exists $long/file.txt] [file exists $long/none] [file readable $long/file.txt]}
t long-glob {glob -tails -directory $long *}
t long-copy {file copy $long/file.txt $long/c.txt; file rename $long/c.txt $long/d.txt; lsort [glob -tails -directory $long *]}
t long-readonly {file attributes $long/d.txt -readonly 1; file attributes $long/d.txt -readonly 0; file writable $long/d.txt}
t long-mtime {file mtime $long/d.txt 1000000000; file mtime $long/d.txt}
t long-source {set f [open $long/s.tcl w]; puts $f {set ::z ok}; close $f; source $long/s.tcl; set z}
t long-normalize {string equal [file normalize $long/../[file tail $long]/FILE.TXT] $long/file.txt}
t long-name {file mkdir $longest; file isdirectory $longest}
t long-name-more {catch {file mkdir n$longest}}
t long-prefix {file exists //?/$long/file.txt}
t long-delete {file delete -force long $longest; file exists long}

set cmd [file join $env(SystemRoot) system32 cmd.exe]
set f [open words.tcl w]; puts $f {puts [list {*}$argv]}; close $f
t exec-words {exec {*}$me words.tcl "a b" {} "c\"d" e\\ "f g\\" {h"i j} {%PATH%} {a&b} \u00e9}
t exec-slash {exec $cmd /c echo hello}
t exec-search {exec cmd /c echo hello}
t exec-status {catch {exec cmd /c exit 3}; lrange $errorCode 0 0}
t exec-none {exec nosuchprogram}
t exec-script {exec words.tcl}
t exec-batch {
    set f [open b.bat w]; puts $f "@echo bat %1 %2"; close $f
    list [exec b.bat 1 "2 3"] [exec ./b 1 2]
}
t exec-environment {set env(FoO) bar; exec cmd /c echo %foo%}
t exec-pipe {set f [open "|cmd /c echo hey"]; set r [gets $f]; close $f; set r}
t exec-file {exec cmd /c echo q > o.txt; file size o.txt}
t exec-current {
    file copy -force [file join $env(SystemRoot) system32 hostname.exe] hereonly.exe
    set r [catch {exec hereonly}]
    set env(NoDefaultCurrentDirectoryInExePath) 1
    lappend r [catch {exec hereonly}] [catch {exec ./hereonly}]
    unset env(NoDefaultCurrentDirectoryInExePath)
    set r
}

set key {HKEY_CURRENT_USER\Software\TclVmTest}
foreach {name arguments} {
    none {} mode {-32bit} unknown {foo} get {get x} get-32 {-32 ge x} set {set a b} keys {keys}
    values {values a b c} delete {delete a b c} type {type a} broadcast {broadcast}
    wrong-mode {-foo get a b} root {keys HKEY_FOO} root-case {keys hkey_users} start {keys \\HKEY_USERS}
    delete-root {delete HKEY_CURRENT_USER}
} {
    t registry-words-$name "tcl::registry $arguments"
}
t registry-delete-none {tcl::registry delete $key}
t registry-open-none {system {tcl::registry values $key}}
t registry-text {tcl::registry set $key a "text \u00e9 \u65e5"; list [tcl::registry get $key a] [tcl::registry type $key a]}
t registry-number {tcl::registry set $key n -1 dword; list [tcl::registry get $key n] [tcl::registry type $key n]}
t registry-big-endian {tcl::registry set $key b 7 dword_big; list [tcl::registry get $key b] [tcl::registry type $key b]}
t registry-many {tcl::registry set $key m {a {b c} \u00e9} multi_sz; list [tcl::registry get $key m] [tcl::registry type $key m]}
t registry-binary {tcl::registry set $key x [binary format H* 00ff8041] binary; binary encode hex [tcl::registry get $key x]}
t registry-type-number {tcl::registry set $key y abc 99; list [tcl::registry get $key y] [tcl::registry type $key y]}
t registry-wrong-number {tcl::registry set $key n x dword}
t registry-wrong-type {tcl::registry set $key n x foo}
t registry-default {tcl::registry set $key {} dflt; tcl::registry get $key {}}
t registry-values {list [lsort [tcl::registry values $key]] [tcl::registry values $key m*]}
t registry-keys {tcl::registry set $key\\s1\\s2 v 1; tcl::registry set $key\\T; list [lsort [tcl::registry keys $key]] [tcl::registry keys $key S*]}
t registry-no-value {system {tcl::registry get $key nope}}
t registry-delete-value {tcl::registry delete $key a; system {tcl::registry delete $key a}}
t registry-delete {tcl::registry delete $key; system {tcl::registry keys $key}}
t registry-machine {expr {"SOFTWARE" in [string toupper [tcl::registry keys HKEY_LOCAL_MACHINE]]}}

# From here on with the library of Tcl 9.1, if TCL_LIBRARY names one.
if {[info commands auto_execok] ne "" || [info exists auto_index(auto_execok)]} {
    set types {.exe exefile .bat batfile .cmd cmdfile .com comfile}
    foreach {extension type} $types {
        if {[catch {tcl::registry get HKEY_CLASSES_ROOT\\$extension ""}]} {
            tcl::registry set HKEY_CLASSES_ROOT\\$extension "" $type
            tcl::registry set HKEY_CLASSES_ROOT\\$type\\shell\\open\\command "" {"%1" %*}
        }
    }
    set paths {HKEY_CURRENT_USER\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths}
    tcl::registry set $paths\\tclvmtest.exe "" {C:\Program Files\x y\t.exe}
    file mkdir ok/bin "ok/sp ace" ok/dir.exe
    touch ok/bin/p1.exe ok/bin/p2.bat ok/bin/p3.cmd ok/bin/p4.com ok/bin/p6 "ok/sp ace/q.exe" ok/here.exe
    set env(PATH) "[file nativename $base/ok/bin];;[file nativename $base/ok/sp\ ace]"
    set env(PATHEXT) .COM\;.EXE\;.BAT\;.CMD
    foreach word {
        p1 p1.exe P1 p2 p2.bat p3 p4 p6 q ok/here ok/here.exe ok/dir ./ok/bin/p2 tclvmtest nope {} a/b/c
    } {
        t execok-$word [list auto_execok $word]
    }
    t execok-system {
        list [string equal -nocase [lindex [auto_execok cmd] 0] [file nativename $cmd]] \
            [lrange [auto_execok dir] 1 end]
    }
    t execok-current {
        cd ok; set r [list [auto_execok here]]
        set env(NoDefaultCurrentDirectoryInExePath) 1; lappend r [auto_execok here]
        unset env(NoDefaultCurrentDirectoryInExePath); cd ..; set r
    }
    tcl::registry delete $paths\\tclvmtest.exe
    t registry-package {package require registry; expr {"SOFTWARE" in [string toupper [registry keys HKEY_CURRENT_USER]]}}
}
cd ..
t delete {file delete -force w; file exists w}
