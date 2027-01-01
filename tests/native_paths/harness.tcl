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

# t name script: print the result of script, or the error.
proc t {name script} {
    set failed [catch {uplevel #0 $script} result]
    set here [list $::base BASE [file nativename $::base] BASE]
    set result [string map $here [string map [list \\\\ \\] $result]]
    set result [string map [list \n {\n} \r {\r} \t {\t}] $result]
    puts "$name\t[expr {$failed == 1 ? "error: " : ""}]$result"
}
# The value, or the number of the system's error, whose text Wine has in
# other words.
proc system {script} {
    if {[catch {uplevel #0 $script} result options]} {
        set code [dict get $options -errorcode]
        if {[lindex $code 0] eq "WINDOWS"} {return [lrange $code 0 1]}
        return -code error $result
    }
    return $result
}
proc touch {args} {
    foreach name $args {close [open $name w]}
}
fconfigure stdout -translation lf -encoding utf-8
set base [pwd]
# The words that start the interpreter under test.
set me [list [info nameofexecutable]]
if {[info exists env(TCL_UNDER_TEST)]} {set me $env(TCL_UNDER_TEST)}
