package require tcltest
namespace import ::tcltest::*
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
proc Make {args} {}
Make
puts $absent
