# fixture 490: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_490 {} {set a:::b 3; eval {puts $a:::b:z}}
if {[catch {p_490} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_490@@
