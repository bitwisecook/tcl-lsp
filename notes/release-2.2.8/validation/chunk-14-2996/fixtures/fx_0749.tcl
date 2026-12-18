# fixture 749: N-a3-10
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_749 {} {set a: 5; set a 6; if 1 "puts \$a:"}
if {[catch {p_749} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_749@@
