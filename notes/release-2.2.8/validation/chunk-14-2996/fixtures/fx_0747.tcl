# fixture 747: N-a3-9
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_747 {} {set a::b 3; set a: 4; if 1 "puts \$a:b"}
if {[catch {p_747} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_747@@
