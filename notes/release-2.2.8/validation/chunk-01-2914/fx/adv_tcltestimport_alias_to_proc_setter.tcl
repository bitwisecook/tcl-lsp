package require tcltest
namespace import ::tcltest::*
proc Impl {args} {global absent; set absent 1}
interp alias {} Make {} ::Impl
Make new
puts $absent
