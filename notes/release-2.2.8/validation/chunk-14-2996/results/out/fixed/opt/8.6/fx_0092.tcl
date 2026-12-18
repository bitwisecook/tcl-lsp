# fixture 92: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_92 {} {; uplevel 0 {puts 3}}
if {[catch {p_92} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_92@@
