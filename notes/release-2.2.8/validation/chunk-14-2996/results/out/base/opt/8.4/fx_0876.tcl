# fixture 876: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_876 {} {set a 3; if 1 "puts \$á"}
if {[catch {p_876} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_876@@
