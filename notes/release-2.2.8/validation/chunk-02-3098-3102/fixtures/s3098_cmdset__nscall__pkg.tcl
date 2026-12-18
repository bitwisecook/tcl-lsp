package require tcltest
proc Make {} {set c set; $c ::absent 1}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
