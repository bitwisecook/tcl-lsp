# Exact requirements with plus and dash suffixes (#2202). tclsh 9.0 and 9.1
# crash on an exact "1.3+-2", so only the earlier releases print that one.
set requirements {
    1.2+x 1.3+x 1.3-x 1.3 1.3+ 1.3- 1.3-2 1.2-1.4 1.3+1 +1.3 1.3x {1.3 }
}
if {$tcl_version < 9.0} {
    lappend requirements 1.3+-2
}
proc report {args} {puts "$args: [catch $args message] $message"}
package provide provided 1.3
foreach requirement $requirements {
    report package require -exact provided $requirement
    report package present -exact provided $requirement
    report package present provided $requirement
    report package vsatisfies 1.3 $requirement
    report package vcompare 1.3 $requirement
}
foreach requirement {1.2+x 1.3+x 1.3-x} {
    package forget available
    package ifneeded available 1.3 {package provide available 1.3}
    package ifneeded available 1.4 {package provide available 1.4}
    report package require -exact available $requirement
}
