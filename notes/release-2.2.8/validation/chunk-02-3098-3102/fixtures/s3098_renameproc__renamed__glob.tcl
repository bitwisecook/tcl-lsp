package require tcltest
namespace import ::tcltest::*
rename proc ::saved
interp alias {} [string trim { proc }] {} ::saved
proc Make {args} {uplevel 1 {set absent 1}}
rename Make Make2
Make2
puts $absent
