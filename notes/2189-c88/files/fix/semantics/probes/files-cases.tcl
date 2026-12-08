package unknown {}
proc row {label script} {
    global errorCode
    set errorCode NONE
    set rc [catch {uplevel #0 $script} result]
    list $label $rc $result $errorCode
}
proc tails {name} {
    set out {}
    foreach f [package files $name] {lappend out [file tail $f]}
    return $out
}
set rows {}
set ::again 0
set dir lib
source [file join $dir index.tcl]
lappend rows [list [row index {package require idxPkg}] [tails idxPkg]]
package ifneeded innerPkg 1.0 {source inner.tcl}
package ifneeded outerPkg 1.0 {source again.tcl; source outer.tcl}
lappend rows [list [row nested {package require outerPkg}] [tails outerPkg] [tails innerPkg] $::again]
package ifneeded brokenPkg 1.0 {source broken.tcl}
lappend rows [list [row broken {package require brokenPkg}] [tails brokenPkg]]
lappend rows [list [row retry {package require brokenPkg}] [tails brokenPkg]]
package ifneeded missingPkg 1.0 {source no-such-file.tcl}
lappend rows [list [row missing {package require missingPkg}] [tails missingPkg]]
package ifneeded nopkgPkg 1.0 {source -nopkg inner.tcl; package provide nopkgPkg 1.0}
lappend rows [list [row nopkg {package require nopkgPkg}] [tails nopkgPkg]]
package provide directPkg 1.0
lappend rows [list [row direct {package files directPkg}] [row unknownPkg {package files neverSeen}]]
source again.tcl
lappend rows [list toplevel [tails {}] $::again]
lappend rows [list [row forget {package forget outerPkg brokenPkg}] [tails outerPkg] [tails brokenPkg] [tails innerPkg]]
lappend rows [list [row arity0 {package files}] [row arity2 {package files a b}]]
lappend rows [list tcl [llength [package files tcl]] [lsort -unique [lmap f [package files tcl] {file tail $f}]]]
join $rows \n
