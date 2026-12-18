package require tcltest
namespace import ::tcltest::*
proc Make {} {eval [list set ::absent 1]}
proc run {} {Make; puts $absent}
run
