# fixture 790: E-outer-read-in-proc-too
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_790 {} {set a::::b 3; puts $a::::b}
p_790
if {[catch {set x $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_790@@
