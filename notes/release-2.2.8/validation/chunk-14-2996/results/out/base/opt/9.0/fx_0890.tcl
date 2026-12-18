# fixture 890: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_890 {} {set a 3; puts [subst "\$a数"]}
if {[catch {p_890} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_890@@
