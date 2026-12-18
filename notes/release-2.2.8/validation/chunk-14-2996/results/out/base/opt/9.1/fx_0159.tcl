# fixture 159: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_159 {} {set a: 3; uplevel 0 "puts \$a:"}
if {[catch {p_159} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_159@@
