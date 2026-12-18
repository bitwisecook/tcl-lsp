package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel #0 {set absent 1}}
proc run {} {Make; puts $absent}
run
