package require tcltest
if {1} {
    ::tcltest::test t1 {d} -body {puts $x}
}
set x 1
