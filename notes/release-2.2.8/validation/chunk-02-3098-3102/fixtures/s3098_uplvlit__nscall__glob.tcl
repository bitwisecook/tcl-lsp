package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel 1 {set absent 1}}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
