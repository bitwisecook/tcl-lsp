package require tcltest
namespace import ::tcltest::*
proc Make {} {set c set; $c ::absent 1}
proc run {} {Make; puts $absent}
run
