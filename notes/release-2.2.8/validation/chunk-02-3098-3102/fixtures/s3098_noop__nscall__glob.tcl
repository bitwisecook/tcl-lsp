package require tcltest
namespace import ::tcltest::*
proc Make {} {}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
