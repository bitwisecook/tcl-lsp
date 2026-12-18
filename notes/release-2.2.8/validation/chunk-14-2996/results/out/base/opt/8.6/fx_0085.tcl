# fixture 85: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_85 {} {set a::b 3; eval "eval {puts \$a::b}"}
if {[catch {p_85} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_85@@
