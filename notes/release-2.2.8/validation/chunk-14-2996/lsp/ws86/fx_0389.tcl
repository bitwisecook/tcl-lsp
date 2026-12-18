# tcl-dialect: tcl8.6
# fixture 389: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_389 {} {set é 3; if 1 "puts \$é"}
if {[catch {p_389} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_389@@
