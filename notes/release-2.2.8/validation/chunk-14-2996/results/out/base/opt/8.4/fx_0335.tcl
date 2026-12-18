# fixture 335: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_335 {} {set 変数 3; uplevel 0 "puts \$変数"}
if {[catch {p_335} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_335@@
