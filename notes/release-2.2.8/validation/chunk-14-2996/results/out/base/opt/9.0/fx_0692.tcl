# fixture 692: S-sink-29
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {long_param} {return [uplevel 0 {set long_param}]}
if {[catch {set long_param 8; puts [F 4]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_692@@
