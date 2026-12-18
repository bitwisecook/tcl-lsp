# fixture 637: P-empty-brace
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_637 {} {set {} 1; if 1 "puts \${}"}
if {[catch {p_637} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_637@@
