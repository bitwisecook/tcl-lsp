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
set rows [list [row available {package files neverSeen}]]
switch -- [lindex $rows 0 1] 0 {
    set ::again 0
    set dir [file join $::base lib]
    source [file join $dir index.tcl]
    lappend rows [list [row index {package require idxPkg}] [tails idxPkg]]
    package ifneeded innerPkg 1.0 [list source [file join $::base inner.tcl]]
    package ifneeded outerPkg 1.0 [list apply {{} {
        source [file join $::base again.tcl]
        source [file join $::base outer.tcl]
    }}]
    lappend rows [list [row nested {package require outerPkg}] [tails outerPkg] [tails innerPkg] $::again]
    package ifneeded brokenPkg 1.0 [list source [file join $::base broken.tcl]]
    lappend rows [list [row broken {package require brokenPkg}] [tails brokenPkg]]
    lappend rows [list [row retry {package require brokenPkg}] [tails brokenPkg]]
    package ifneeded missingPkg 1.0 [list source [file join $::base no-such-file.tcl]]
    lappend rows [list [lindex [row missing {package require missingPkg}] 1] [tails missingPkg]]
    package ifneeded nopkgPkg 1.0 [list apply {{} {
        source -nopkg [file join $::base nopkg.tcl]
        package provide nopkgPkg 1.0
    }}]
    lappend rows [list [row nopkg {package require nopkgPkg}] [tails nopkgPkg] [tails nopkgInner]]
    package ifneeded encPkg 1.0 [list source -encoding nosuchenc [file join $::base inner.tcl]]
    lappend rows [list [row encoding {package require encPkg}] [tails encPkg]]
    package ifneeded selfPkg 1.0 [list apply {{} {
        source [file join $::base again.tcl]
        package forget selfPkg
        source [file join $::base again.tcl]
        package provide selfPkg 1.0
    }}]
    lappend rows [list [row self {package require selfPkg}] [tails selfPkg]]
    package provide directPkg 1.0
    lappend rows [list [row direct {package files directPkg}] [row provided {package require directPkg}] [tails directPkg]]
    source [file join $::base again.tcl]
    lappend rows [list toplevel [tails {}] $::again]
    lappend rows [list [row forget {package forget outerPkg brokenPkg}] [tails outerPkg] [tails brokenPkg] [tails innerPkg]]
    package ifneeded innerPkg 2.0 {package provide innerPkg 2.0}
    lappend rows [list reregister [tails innerPkg]]
    lappend rows [list [row arity0 {package files}] [row arity2 {package files a b}]]
}
join $rows \n
