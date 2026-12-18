package require tcltest
namespace import ::tcltest::*
proc Make {} {global absent; set absent 1}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
