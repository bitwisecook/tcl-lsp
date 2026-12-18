package require tcltest
namespace import ::tcltest::*
proc Make {} {set c set; $c ::absent 1}
rename Make Make2
Make2
puts $absent
