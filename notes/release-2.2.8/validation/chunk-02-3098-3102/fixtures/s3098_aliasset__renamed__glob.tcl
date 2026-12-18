package require tcltest
namespace import ::tcltest::*
interp alias {} Make {} set ::absent 1
rename Make Make2
Make2
puts $absent
