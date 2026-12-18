package require tcltest
namespace import ::tcltest::*
foreach i {1 2} {
    test a-$i {d} -body {}
    test b-$i {d} -body {}
    test c-$i {d} -body {}
}
