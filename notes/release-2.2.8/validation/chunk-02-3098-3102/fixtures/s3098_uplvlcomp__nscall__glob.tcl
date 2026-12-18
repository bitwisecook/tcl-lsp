package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
namespace eval ns {proc go {} {::Make}}
ns::go
puts $absent
