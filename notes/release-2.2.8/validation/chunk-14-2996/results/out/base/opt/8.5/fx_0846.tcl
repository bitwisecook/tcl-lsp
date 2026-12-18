# fixture 846: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_846 {} {set a 3; puts [subst "\$aت"]}
if {[catch {p_846} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_846@@
