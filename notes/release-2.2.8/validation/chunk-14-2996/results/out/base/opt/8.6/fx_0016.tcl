# fixture 16: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_16 {} {; puts 3}
if {[catch {p_16} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_16@@
