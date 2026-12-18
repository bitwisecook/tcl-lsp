# fixture 73: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_73 {} {; catch {puts 3} r; puts "r=$r"}
if {[catch {p_73} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_73@@
