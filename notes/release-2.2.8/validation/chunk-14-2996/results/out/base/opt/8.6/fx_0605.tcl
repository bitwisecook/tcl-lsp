# fixture 605: P-arr-sp
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_605 {} {set a(b c) 1; if 1 "puts \$a(b c)"}
if {[catch {p_605} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_605@@
