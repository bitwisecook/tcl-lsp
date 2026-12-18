# fixture 661: P-dollar-na-first
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_661 {} {set م 3; if 1 "puts \$م"}
if {[catch {p_661} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_661@@
