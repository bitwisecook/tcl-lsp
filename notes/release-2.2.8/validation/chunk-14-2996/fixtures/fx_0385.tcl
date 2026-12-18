# fixture 385: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_385 {} {set naïve 3; uplevel 0 "puts \$naïve"}
if {[catch {p_385} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_385@@
