# fixture 806: E-dyn-global2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_806 {} {set ::x 1; global x; set x 3; puts $::x}
if {[catch {p_806} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_806@@
