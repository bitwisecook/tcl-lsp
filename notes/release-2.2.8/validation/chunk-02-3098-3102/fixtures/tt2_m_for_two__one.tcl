package require tcltest
namespace import ::tcltest::test
for {set i 0} {$i < 2} {incr i} {
    test a$i {d} -body {}
    test b$i {d} -body {}
}
