package require tcltest
namespace import ::tcltest::*
proc Make {} {set v absent; eval set ::$v 1}
rename Make Make2
Make2
puts $absent
