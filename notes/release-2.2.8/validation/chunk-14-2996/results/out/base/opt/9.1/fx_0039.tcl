# fixture 39: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_39 {} {set ::g 3; puts "<$::g>"}
if {[catch {p_39} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_39@@
