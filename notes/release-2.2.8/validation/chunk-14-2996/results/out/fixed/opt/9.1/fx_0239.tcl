# fixture 239: P-nest2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_239 {} {set a:b 3; eval "eval {puts \$a:b}"}
if {[catch {p_239} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_239@@
