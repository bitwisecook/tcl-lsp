# fixture 869: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_869 {} {set é 3; eval {puts $é}}
if {[catch {p_869} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_869@@
