package require tcltest
foreach i {1} {
    foreach j {a} {
        ::tcltest::test a$i$j {d} -body {}
        ::tcltest::test b$i$j {d} -body {}
    }
}
