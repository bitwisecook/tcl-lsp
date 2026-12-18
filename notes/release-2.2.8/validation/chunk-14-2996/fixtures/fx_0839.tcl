# fixture 839: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_839 {} {set م 3; puts $مم}
if {[catch {p_839} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_839@@
