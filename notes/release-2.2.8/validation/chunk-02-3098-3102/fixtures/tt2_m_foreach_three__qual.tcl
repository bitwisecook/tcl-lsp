package require tcltest
foreach i {1 2} {
    ::tcltest::test a-$i {d} -body {}
    ::tcltest::test b-$i {d} -body {}
    ::tcltest::test c-$i {d} -body {}
}
