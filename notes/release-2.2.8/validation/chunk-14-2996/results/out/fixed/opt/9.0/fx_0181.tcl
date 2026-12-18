# fixture 181: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_181 {} {set a:: 3; uplevel 0 "puts \$a::"}
if {[catch {p_181} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_181@@
