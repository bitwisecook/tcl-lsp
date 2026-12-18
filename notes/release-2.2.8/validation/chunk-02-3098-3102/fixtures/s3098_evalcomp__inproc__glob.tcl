package require tcltest
namespace import ::tcltest::*
proc Make {} {set v absent; eval set ::$v 1}
proc run {} {Make; puts $absent}
run
