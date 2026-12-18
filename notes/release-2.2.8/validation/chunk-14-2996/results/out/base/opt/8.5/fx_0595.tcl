# fixture 595: P-arr-ns
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_595 {} {set a::b(k) 1; if 1 "puts \$a::b(k)"}
if {[catch {p_595} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_595@@
