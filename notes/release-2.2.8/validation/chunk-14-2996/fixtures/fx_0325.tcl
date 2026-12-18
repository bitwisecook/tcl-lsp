# fixture 325: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_325 {} {set café 3; puts "<$café>"}
if {[catch {p_325} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_325@@
