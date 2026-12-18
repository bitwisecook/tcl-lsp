# fixture 215: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_215 {} {set :a 3; puts "<$:a>"}
if {[catch {p_215} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_215@@
