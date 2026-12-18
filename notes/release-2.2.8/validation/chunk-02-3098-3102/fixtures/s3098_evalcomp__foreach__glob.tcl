package require tcltest
namespace import ::tcltest::*
proc Make {} {set v absent; eval set ::$v 1}
foreach i {1 2} {Make}
puts $absent
