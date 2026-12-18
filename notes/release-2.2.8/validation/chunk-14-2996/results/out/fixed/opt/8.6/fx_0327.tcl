# fixture 327: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_327 {} {set café 3; eval "eval {puts \$café}"}
if {[catch {p_327} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_327@@
