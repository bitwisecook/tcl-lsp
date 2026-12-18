# fixture 545: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_545 {} {set café 3; if 1 "puts \$café.z"}
if {[catch {p_545} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_545@@
