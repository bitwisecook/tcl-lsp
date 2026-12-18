# fixture 629: P-brace-arrelem2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_629 {} {set {a b}(c) 1; eval {puts ${a b}(c)}}
if {[catch {p_629} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_629@@
