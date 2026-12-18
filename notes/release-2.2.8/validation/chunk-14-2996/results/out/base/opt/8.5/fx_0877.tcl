# fixture 877: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_877 {} {set a 3; eval {puts $á}}
if {[catch {p_877} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_877@@
