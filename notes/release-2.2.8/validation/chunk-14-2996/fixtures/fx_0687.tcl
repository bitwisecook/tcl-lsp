# fixture 687: S-sink-24
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set x 5; set x 6; return [eval {set x}]}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_687@@
