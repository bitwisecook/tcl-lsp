package require tcltest
namespace import ::tcltest::*
proc Make {n} {upvar 1 $n a; set a 1}
namespace eval ns {proc go {} {::Make absent}}
ns::go
puts $absent
