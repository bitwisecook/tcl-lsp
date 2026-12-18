# fixture 587: P-arr-var
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_587 {} {set i x; set a(x) 5; if 1 "puts \$a(\$i)"}
if {[catch {p_587} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_587@@
