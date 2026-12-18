package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {dict for {k v} {a 1} {}} -cleanup {puts $v}
