# tcl-dialect: tcl8.4
# fixture 383: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_383 {} {set naïve 3; if 1 "puts \$naïve"}
if {[catch {p_383} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_383@@
