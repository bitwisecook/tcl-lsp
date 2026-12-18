# fixture 786: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_786 {} {set café::z 3; puts $café::z}
p_786
if {[catch {set x $café::z} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_786@@
