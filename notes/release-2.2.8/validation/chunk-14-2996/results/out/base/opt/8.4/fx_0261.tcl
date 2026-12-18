# fixture 261: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_261 {} {set ::::n::v 3; eval "eval {puts \$::::n::v}"}
if {[catch {p_261} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_261@@
