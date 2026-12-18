# fixture 791: E-dyn-setname
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_791 {} {set v x; set x 3; puts [set $v]}
if {[catch {p_791} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_791@@
