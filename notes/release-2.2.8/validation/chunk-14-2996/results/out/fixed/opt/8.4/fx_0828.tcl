# fixture 828: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_828 {} {set م 3; if 1 "puts \$م"}
if {[catch {p_828} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_828@@
