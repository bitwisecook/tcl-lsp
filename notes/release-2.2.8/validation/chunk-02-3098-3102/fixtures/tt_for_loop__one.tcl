package require tcltest
namespace import ::tcltest::test
for {set i 0} {$i < 2} {incr i} {
    test t$i {d} -body {}
}
