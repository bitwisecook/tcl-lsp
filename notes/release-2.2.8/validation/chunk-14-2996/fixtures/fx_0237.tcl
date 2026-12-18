# fixture 237: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_237 {} {set a:b 3; puts "<$a:b>"}
if {[catch {p_237} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_237@@
