package require tcltest
namespace import ::tcltest::*
interp alias {} Make {} set ::absent 1
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
