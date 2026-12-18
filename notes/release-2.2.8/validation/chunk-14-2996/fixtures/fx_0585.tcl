# fixture 585: P-arr-lit
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_585 {} {set a(x) 1; if 1 "puts \$a(x)"}
if {[catch {p_585} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_585@@
