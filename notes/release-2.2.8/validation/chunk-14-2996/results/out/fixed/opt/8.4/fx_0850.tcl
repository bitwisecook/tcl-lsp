# fixture 850: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_850 {} {set š 3; puts [subst "\$š"]}
if {[catch {p_850} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_850@@
