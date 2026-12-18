# fixture 888: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_888 {} {set a 3; if 1 "puts \$a数"}
if {[catch {p_888} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_888@@
