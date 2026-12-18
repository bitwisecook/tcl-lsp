# fixture 752: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_752 {} {set a::b 3; }
p_752
if {[catch {if 1 "set x \$a::b"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_752@@
