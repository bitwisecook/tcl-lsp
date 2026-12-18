# fixture 83: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_83 {} {set a::b 3; puts "<$a::b>"}
if {[catch {p_83} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_83@@
