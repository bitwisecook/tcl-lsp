package require tcltest
set n 1
if {$n} {
    ::tcltest::test t$n {d} -body {}
}
