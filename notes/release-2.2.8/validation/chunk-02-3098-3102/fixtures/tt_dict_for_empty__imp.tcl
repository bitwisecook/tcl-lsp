package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {dict for {k v} {} {}; puts $k}
