# fixture 269: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_269 {} {set م 3; uplevel 0 "puts \$م"}
if {[catch {p_269} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_269@@
