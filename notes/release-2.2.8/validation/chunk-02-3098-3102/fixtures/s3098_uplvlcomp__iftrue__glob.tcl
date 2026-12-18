package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
if {1} {Make}
puts $absent
