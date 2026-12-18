package require tcltest
namespace import ::tcltest::*
proc Make {} {eval {set ::absent 1}}
proc run {} {Make; puts $absent}
run
