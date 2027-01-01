package require tcltest
namespace import ::tcltest::*
proc mytest {n b r} {test $n desc -body $b -result $r}
mytest a {string length} 1
