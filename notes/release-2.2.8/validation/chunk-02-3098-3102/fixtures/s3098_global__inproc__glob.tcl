package require tcltest
namespace import ::tcltest::*
proc Make {} {global absent; set absent 1}
proc run {} {Make; puts $absent}
run
