# fixture 849: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_849 {} {set š 3; eval {puts $š}}
if {[catch {p_849} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_849@@
