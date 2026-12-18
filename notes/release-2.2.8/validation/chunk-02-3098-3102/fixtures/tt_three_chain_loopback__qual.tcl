package require tcltest
foreach i {1 2} {
    ::tcltest::test t$i {d} -body {puts $x}
    ::tcltest::test u$i {d} -body {set x 1}
}
