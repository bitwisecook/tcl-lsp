package require tcltest
proc Make {} {uplevel 1 {set absent 1}}
namespace ensemble create -command E -map {m Make}
E m
puts $absent
