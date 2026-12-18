package require tcltest
proc Make {} {eval {set ::absent 1}}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
