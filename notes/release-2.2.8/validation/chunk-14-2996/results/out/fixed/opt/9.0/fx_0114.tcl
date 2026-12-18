# fixture 114: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_114 {} {; uplevel 0 {puts 3}}
if {[catch {p_114} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_114@@
