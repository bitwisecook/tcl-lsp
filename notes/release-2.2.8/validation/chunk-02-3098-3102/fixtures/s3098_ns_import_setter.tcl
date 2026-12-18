package require tcltest
namespace eval ns {proc Make {} {uplevel 1 {set absent 1}}; namespace export Make}
namespace import ns::*
Make
puts $absent
