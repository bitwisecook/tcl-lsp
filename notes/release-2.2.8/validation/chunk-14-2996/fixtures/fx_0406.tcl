# fixture 406: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_406 {} {set a::م 3; puts "<$a::م>"}
if {[catch {p_406} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_406@@
