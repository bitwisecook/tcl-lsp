# fixture 813: E-dyn-expr-str
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_813 {} {set x abc; puts 1}
if {[catch {p_813} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_813@@
