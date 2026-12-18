package require tcltest
foreach i {1 2} {
    ::tcltest::test t$i {d} -body {puts $nope}
}
