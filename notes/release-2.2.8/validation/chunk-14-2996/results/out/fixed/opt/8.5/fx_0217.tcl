# fixture 217: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_217 {} {set :a 3; eval "eval {puts \$:a}"}
if {[catch {p_217} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_217@@
