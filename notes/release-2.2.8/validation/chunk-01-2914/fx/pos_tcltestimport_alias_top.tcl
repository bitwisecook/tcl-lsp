package require tcltest
namespace import ::tcltest::*
proc Impl {args} {return obj}
interp alias {} Make {} Impl
set q [Make new]
puts $absent
