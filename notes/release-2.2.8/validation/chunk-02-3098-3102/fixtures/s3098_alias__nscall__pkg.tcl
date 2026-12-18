package require tcltest
proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
