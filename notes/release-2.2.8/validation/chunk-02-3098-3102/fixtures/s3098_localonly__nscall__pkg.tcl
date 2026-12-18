package require tcltest
proc Make {} {set absent 1}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
