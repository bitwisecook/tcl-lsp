# fixture 816: E-dyn-switch
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_816 {} {set x 3; switch 1 1 "puts \$x"}
if {[catch {p_816} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_816@@
