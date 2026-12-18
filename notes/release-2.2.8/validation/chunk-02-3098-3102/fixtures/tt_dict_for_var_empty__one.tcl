package require tcltest
namespace import ::tcltest::test
set d {}
test t1 {d} -body {dict for {k v} $d {}; puts $k}
