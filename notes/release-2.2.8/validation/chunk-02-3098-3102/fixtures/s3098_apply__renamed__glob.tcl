package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {set ::absent 1}}}
rename Make Make2
Make2
puts $absent
