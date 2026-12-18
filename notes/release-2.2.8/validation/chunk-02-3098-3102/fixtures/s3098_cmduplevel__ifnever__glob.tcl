package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
if {[llength $::argv] > 5} {Make}
puts $absent
