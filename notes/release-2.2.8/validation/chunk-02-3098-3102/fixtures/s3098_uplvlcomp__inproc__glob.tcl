package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
proc run {} {Make; puts $absent}
run
