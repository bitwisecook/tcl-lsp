# fixture 509: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_509 {} {set a::b 3; if 1 "puts \$a::b:z"}
if {[catch {p_509} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_509@@
