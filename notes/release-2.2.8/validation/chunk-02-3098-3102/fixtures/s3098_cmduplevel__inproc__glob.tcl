package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
proc run {} {Make; puts $absent}
run
