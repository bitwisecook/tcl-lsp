# fixture 764: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_764 {} {set a::b::c 3; }
p_764
if {[catch {if 1 "set x \$a::b::c"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_764@@
