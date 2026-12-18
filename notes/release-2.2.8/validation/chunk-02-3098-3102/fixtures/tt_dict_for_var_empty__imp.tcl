package require tcltest
namespace import ::tcltest::*
set d {}
test t1 {d} -body {dict for {k v} $d {}; puts $k}
