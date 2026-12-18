# fixture 815: E-dyn-expr-q
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_815 {} {set x 3; puts [expr "max(\$x, 1)"]}
if {[catch {p_815} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_815@@
