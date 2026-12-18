package require tcltest
namespace import ::tcltest::*
interp alias {} Make {} set ::absent 1
Make
Make
puts $absent
