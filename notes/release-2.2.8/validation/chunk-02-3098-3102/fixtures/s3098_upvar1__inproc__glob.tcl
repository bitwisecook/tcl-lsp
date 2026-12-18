package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar 1 absent a; set a 1}
proc run {} {Make; puts $absent}
run
