package require tcltest
namespace eval ns {proc Make {} {uplevel 1 {set absent 1}}}
ns::Make
puts $absent
