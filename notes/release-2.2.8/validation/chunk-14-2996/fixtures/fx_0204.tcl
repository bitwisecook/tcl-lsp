# fixture 204: P-catq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_204 {} {set :a 3; catch "set ::out \$:a" r; puts $r}
if {[catch {p_204} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_204@@
