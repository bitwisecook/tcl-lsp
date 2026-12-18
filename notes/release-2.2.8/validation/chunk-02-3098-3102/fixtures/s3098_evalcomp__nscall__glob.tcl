package require tcltest
namespace import ::tcltest::*
proc Make {} {set v absent; eval set ::$v 1}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
