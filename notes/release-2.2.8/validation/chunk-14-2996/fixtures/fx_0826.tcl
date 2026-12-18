# fixture 826: E-dyn-nsvar-eval
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_826 {} {set a::b 3; puts [namespace eval a {set b}]}
if {[catch {p_826} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_826@@
