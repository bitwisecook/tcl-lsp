# fixture 214: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_214 {} {set :a 3; puts $:a}
if {[catch {p_214} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_214@@
