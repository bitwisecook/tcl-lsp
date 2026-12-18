# fixture 694: S-sink-31
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {long_param} {return [expr {$long_param + 1}]}
if {[catch {puts [F 4]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_694@@
