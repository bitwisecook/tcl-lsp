package require tcltest
namespace import ::tcltest::*
proc Make {} {}
proc run {} {Make; puts $absent}
run
