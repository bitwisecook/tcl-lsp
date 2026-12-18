# fixture 829: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_829 {} {set م 3; eval {puts $م}}
if {[catch {p_829} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_829@@
