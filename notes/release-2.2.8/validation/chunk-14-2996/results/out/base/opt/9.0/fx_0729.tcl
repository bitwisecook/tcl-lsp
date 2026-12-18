# fixture 729: N-upv1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_729 {} {upvar #0 gg v; set v 3; puts $gg}
if {[catch {p_729} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_729@@
