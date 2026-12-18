# fixture 487: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_487 {} {set a:::b 3; if 1 "puts \$a:::b-z"}
if {[catch {p_487} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_487@@
