package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
foreach i {1 2} {Make}
puts $absent
