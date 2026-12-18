# fixture 655: P-dollar-paren
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_655 {} {set x 3; if 1 "puts \$(x)"}
if {[catch {p_655} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_655@@
