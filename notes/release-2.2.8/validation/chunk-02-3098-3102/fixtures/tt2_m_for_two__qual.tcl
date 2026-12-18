package require tcltest
for {set i 0} {$i < 2} {incr i} {
    ::tcltest::test a$i {d} -body {}
    ::tcltest::test b$i {d} -body {}
}
