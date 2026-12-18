package require tcltest
namespace import ::tcltest::*
interp alias {} Make {} set ::absent 1
proc run {} {Make; puts $absent}
run
