# fixture 549: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_549 {} {set café 3; if 1 "puts \$café:z"}
if {[catch {p_549} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_549@@
