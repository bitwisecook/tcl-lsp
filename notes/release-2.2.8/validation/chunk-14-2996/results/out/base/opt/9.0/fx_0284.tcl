# fixture 284: P-nest3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_284 {} {set م 3; puts [eval "set r \$م"]}
if {[catch {p_284} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_284@@
