# fixture 334: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_334 {} {set 変数 3; uplevel 0 {puts $変数}}
if {[catch {p_334} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_334@@
