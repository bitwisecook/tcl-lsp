# fixture 414: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_414 {} {set αβγ 3; eval {puts $αβγ}}
if {[catch {p_414} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_414@@
