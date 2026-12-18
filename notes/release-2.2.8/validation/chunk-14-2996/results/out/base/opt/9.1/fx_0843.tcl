# fixture 843: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_843 {} {set a 3; puts $aم}
if {[catch {p_843} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_843@@
