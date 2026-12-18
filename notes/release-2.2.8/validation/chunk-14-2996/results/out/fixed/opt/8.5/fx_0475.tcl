# fixture 475: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_475 {} {set x 3; eval {puts $x(1)}}
if {[catch {p_475} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_475@@
