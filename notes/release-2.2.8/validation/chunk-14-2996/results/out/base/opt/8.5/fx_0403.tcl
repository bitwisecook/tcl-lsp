# fixture 403: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_403 {} {set a::م 3; uplevel 0 "puts \$a::م"}
if {[catch {p_403} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_403@@
