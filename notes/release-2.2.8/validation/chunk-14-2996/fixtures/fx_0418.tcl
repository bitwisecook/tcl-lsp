# fixture 418: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_418 {} {set αβγ 3; puts "<$αβγ>"}
if {[catch {p_418} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_418@@
