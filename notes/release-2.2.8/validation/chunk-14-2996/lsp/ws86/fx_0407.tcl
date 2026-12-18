# tcl-dialect: tcl8.6
# fixture 407: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_407 {} {set م::a 3; if 1 "puts \$م::a"}
if {[catch {p_407} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_407@@
