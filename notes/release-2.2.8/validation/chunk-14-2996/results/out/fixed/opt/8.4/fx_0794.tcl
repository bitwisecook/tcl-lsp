# fixture 794: E-dyn-upvar
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_794 {} {set x 3; upvar 0 x y; puts $y}
if {[catch {p_794} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_794@@
