# fixture 413: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_413 {} {set αβγ 3; if 1 "puts \$αβγ"}
if {[catch {p_413} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_413@@
