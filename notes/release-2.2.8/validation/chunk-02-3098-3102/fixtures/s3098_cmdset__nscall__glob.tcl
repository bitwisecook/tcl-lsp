package require tcltest
namespace import ::tcltest::*
proc Make {} {set c set; $c ::absent 1}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
