package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
