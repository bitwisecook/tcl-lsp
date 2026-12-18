# fixture 589: P-arr-eval
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_589 {} {set arr(1) 2; eval {puts $arr(1)}}
if {[catch {p_589} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_589@@
