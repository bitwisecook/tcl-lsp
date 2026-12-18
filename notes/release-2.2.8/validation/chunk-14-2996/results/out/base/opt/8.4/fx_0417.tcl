# fixture 417: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_417 {} {; puts [expr "\$αβγ + 1"]}
if {[catch {p_417} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_417@@
