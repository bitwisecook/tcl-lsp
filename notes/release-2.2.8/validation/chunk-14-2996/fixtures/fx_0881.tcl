# fixture 881: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_881 {} {set šł 3; eval {puts $šł}}
if {[catch {p_881} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_881@@
