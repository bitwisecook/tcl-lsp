# fixture 652: P-esc-dollar-end
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_652 {} {set x 3; if 1 "puts \$"}
if {[catch {p_652} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_652@@
