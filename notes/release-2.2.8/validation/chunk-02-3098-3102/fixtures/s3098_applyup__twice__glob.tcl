package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}
Make
Make
puts $absent
