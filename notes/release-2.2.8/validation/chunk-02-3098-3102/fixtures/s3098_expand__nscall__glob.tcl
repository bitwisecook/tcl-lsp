package require tcltest
namespace import ::tcltest::*
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
