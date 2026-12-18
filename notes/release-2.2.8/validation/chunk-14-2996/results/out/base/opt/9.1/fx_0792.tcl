# fixture 792: E-dyn-evalset
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_792 {} {set x 3; eval "set y \$x"; puts $y}
if {[catch {p_792} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_792@@
