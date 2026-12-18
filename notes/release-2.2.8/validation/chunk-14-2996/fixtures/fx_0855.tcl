# fixture 855: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_855 {} {set š 3; puts $šx}
if {[catch {p_855} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_855@@
