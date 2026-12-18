# fixture 70: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_70 {} {; uplevel 0 {puts 3}}
if {[catch {p_70} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_70@@
