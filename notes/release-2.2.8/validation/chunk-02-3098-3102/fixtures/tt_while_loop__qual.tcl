package require tcltest
set i 0
while {$i < 2} {
    ::tcltest::test t$i {d} -body {}
    incr i
}
