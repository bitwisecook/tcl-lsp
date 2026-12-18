package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar #0 absent a; set a 1}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
