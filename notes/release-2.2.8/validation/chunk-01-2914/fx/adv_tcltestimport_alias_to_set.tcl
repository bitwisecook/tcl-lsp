package require tcltest
namespace import ::tcltest::*
interp alias {} Mk {} set absent 1
Mk
puts $absent
