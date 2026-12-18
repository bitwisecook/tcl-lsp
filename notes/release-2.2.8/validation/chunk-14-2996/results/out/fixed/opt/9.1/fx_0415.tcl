# fixture 415: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_415 {} {set αβγ 3; uplevel 0 "puts \$αβγ"}
if {[catch {p_415} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_415@@
