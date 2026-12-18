# fixture 283: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_283 {} {set م 3; eval "eval {puts \$م}"}
if {[catch {p_283} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_283@@
