# fixture 859: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_859 {} {set ł 3; puts $ł}
if {[catch {p_859} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_859@@
