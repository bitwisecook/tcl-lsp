# fixture 366: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_366 {} {; eval {puts 3}}
if {[catch {p_366} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_366@@
