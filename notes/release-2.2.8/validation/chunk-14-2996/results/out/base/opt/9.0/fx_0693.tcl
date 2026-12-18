# fixture 693: S-sink-30
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {long_param} {upvar 0 long_param q; return $q}
if {[catch {puts [F 4]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_693@@
