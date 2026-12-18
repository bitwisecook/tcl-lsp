# fixture 281: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_281 {} {set م 3; puts "<$م>"}
if {[catch {p_281} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_281@@
