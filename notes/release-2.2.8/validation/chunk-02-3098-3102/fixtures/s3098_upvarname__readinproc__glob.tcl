package require tcltest
namespace import ::tcltest::*
proc Make {n} {upvar 1 $n a; set a 1}
Make absent
proc show {} {puts $::absent}
show
