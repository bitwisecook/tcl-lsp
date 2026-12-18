# fixture 117: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_117 {} {; catch {puts 3} r; puts "r=$r"}
if {[catch {p_117} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_117@@
