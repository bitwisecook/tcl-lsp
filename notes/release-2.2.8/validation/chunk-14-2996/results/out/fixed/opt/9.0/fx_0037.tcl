# fixture 37: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_37 {} {set ::g 3; foreach e {1} "puts \$::g"}
if {[catch {p_37} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_37@@
