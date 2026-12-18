# fixture 858: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_858 {} {set ł 3; puts [subst "\$ł"]}
if {[catch {p_858} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_858@@
