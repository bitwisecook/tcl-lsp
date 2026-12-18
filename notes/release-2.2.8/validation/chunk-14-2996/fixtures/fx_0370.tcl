# fixture 370: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_370 {} {set a::b::c 3; puts "<$a::b::c>"}
if {[catch {p_370} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_370@@
