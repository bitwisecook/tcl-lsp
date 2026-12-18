# fixture 853: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_853 {} {set š 3; eval {puts $šx}}
if {[catch {p_853} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_853@@
