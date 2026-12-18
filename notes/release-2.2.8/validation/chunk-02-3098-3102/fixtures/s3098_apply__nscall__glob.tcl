package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {set ::absent 1}}}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
