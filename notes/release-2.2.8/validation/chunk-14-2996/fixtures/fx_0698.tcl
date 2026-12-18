# fixture 698: S-sink-35
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set vvv 3; return [eval {set vvv}]}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_698@@
