# fixture 591: P-arr-na
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_591 {} {set م(k) 1; if 1 "puts \$م(k)"}
if {[catch {p_591} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_591@@
