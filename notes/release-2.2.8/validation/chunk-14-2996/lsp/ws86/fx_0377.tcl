# tcl-dialect: tcl8.6
# fixture 377: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_377 {} {set привет 3; if 1 "puts \$привет"}
if {[catch {p_377} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_377@@
