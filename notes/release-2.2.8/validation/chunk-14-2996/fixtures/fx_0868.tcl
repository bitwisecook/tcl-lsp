# fixture 868: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_868 {} {set é 3; if 1 "puts \$é"}
if {[catch {p_868} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_868@@
