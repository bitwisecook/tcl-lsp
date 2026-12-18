package require tcltest
namespace import ::tcltest::*
proc Make {} {set c set; $c ::absent 1}
foreach i {1 2} {Make}
puts $absent
