# fixture 291: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_291 {} {set متغير 3; uplevel 0 "puts \$متغير"}
if {[catch {p_291} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_291@@
