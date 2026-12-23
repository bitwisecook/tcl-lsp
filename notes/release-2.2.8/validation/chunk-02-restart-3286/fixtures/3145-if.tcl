package require tcltest
set v 1
if {$v} {
    ::tcltest::test a-$v {d} -body {}
    ::tcltest::test b-$v {d} -body {}
}
