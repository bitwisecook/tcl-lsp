# fixture 841: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_841 {} {set a 3; eval {puts $aم}}
if {[catch {p_841} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_841@@
