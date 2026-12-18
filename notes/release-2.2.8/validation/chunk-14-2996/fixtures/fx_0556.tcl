# fixture 556: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_556 {} {set café 3; if 1 "puts \$café[expr 1]"}
if {[catch {p_556} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_556@@
