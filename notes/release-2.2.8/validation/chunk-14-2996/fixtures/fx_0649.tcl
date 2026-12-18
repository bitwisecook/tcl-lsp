# fixture 649: P-esc-uni-na
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_649 {} {set م 3; if 1 "puts \u0024م"}
if {[catch {p_649} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_649@@
