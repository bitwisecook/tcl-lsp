package require tcltest
namespace import ::tcltest::*
proc Make {} {eval [list set ::absent 1]}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
