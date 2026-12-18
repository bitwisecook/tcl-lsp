# fixture 391: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_391 {} {set é 3; uplevel 0 "puts \$é"}
if {[catch {p_391} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_391@@
