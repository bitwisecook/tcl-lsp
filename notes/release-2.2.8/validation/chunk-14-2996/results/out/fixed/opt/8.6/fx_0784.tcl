# fixture 784: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_784 {} {set café::z 3; }
p_784
if {[catch {if 1 "set x \$café::z"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_784@@
