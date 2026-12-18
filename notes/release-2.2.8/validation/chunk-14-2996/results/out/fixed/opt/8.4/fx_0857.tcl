# fixture 857: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_857 {} {set ł 3; eval {puts $ł}}
if {[catch {p_857} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_857@@
