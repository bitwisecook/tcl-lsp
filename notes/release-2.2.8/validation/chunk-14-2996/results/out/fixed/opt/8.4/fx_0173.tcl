# fixture 173: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_173 {} {set a: 3; eval "eval {puts \$a:}"}
if {[catch {p_173} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_173@@
