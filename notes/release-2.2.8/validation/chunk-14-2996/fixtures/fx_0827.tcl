# fixture 827: E-dyn-nsvar-eval2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_827 {} {set a:::b 3; puts [namespace eval a {set :b}]}
if {[catch {p_827} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_827@@
