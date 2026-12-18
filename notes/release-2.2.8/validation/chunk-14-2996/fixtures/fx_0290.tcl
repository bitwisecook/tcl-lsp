# fixture 290: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_290 {} {set متغير 3; uplevel 0 {puts $متغير}}
if {[catch {p_290} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_290@@
