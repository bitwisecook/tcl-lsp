# fixture 593: P-arr-cafe
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_593 {} {set café(k) 1; if 1 "puts \$café(k)"}
if {[catch {p_593} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_593@@
