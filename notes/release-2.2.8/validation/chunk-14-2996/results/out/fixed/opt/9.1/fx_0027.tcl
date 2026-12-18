# fixture 27: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_27 {} {set ::g 3; uplevel 0 "puts \$::g"}
if {[catch {p_27} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_27@@
