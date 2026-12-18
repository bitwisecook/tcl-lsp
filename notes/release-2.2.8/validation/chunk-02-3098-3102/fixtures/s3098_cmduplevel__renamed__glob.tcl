package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
rename Make Make2
Make2
puts $absent
