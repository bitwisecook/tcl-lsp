# fixture 382: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_382 {} {set привет 3; puts "<$привет>"}
if {[catch {p_382} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_382@@
