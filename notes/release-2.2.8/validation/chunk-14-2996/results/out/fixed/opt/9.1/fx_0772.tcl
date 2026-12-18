# fixture 772: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_772 {} {set ::::a::b 3; }
p_772
if {[catch {if 1 "set x \$::::a::b"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_772@@
