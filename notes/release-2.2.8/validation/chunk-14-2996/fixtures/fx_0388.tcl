# fixture 388: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_388 {} {set naïve 3; puts "<$naïve>"}
if {[catch {p_388} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_388@@
