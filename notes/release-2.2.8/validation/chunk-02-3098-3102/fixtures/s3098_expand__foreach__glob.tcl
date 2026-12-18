package require tcltest
namespace import ::tcltest::*
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
foreach i {1 2} {Make}
puts $absent
