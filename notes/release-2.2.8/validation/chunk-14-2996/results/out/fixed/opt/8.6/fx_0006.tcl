# fixture 6: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_6 {} {set x 3; catch "set ::out \$x" r; puts $r}
if {[catch {p_6} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_6@@
