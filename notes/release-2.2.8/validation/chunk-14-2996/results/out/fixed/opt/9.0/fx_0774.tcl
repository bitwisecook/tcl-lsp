# fixture 774: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_774 {} {set ::::a::b 3; puts $::::a::b}
p_774
if {[catch {set x $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_774@@
