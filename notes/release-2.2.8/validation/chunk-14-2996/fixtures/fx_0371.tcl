# fixture 371: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_371 {} {set a::: 3; if 1 "puts \$a:::"}
if {[catch {p_371} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_371@@
