# fixture 776: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_776 {} {set n::v 3; }
p_776
if {[catch {if 1 "set x \$n::v"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_776@@
