package require tcltest
namespace import ::tcltest::test
foreach i {1} {
    foreach j {a} {
        test a$i$j {d} -body {}
        test b$i$j {d} -body {}
    }
}
