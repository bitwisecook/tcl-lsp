# fixture 346: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_346 {} {; puts $変数}
if {[catch {p_346} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_346@@
