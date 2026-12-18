# fixture 861: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_861 {} {set 数 3; eval {puts $数}}
if {[catch {p_861} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_861@@
