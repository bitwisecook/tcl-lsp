# fixture 115: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_115 {} {set a::::b 3; uplevel 0 "puts \$a::::b"}
if {[catch {p_115} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_115@@
