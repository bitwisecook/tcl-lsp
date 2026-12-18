# fixture 205: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_205 {} {set :a 3; catch {puts $:a} r; puts "r=$r"}
if {[catch {p_205} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_205@@
