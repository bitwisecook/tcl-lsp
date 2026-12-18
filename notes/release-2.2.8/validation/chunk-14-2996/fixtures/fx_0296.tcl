# fixture 296: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_296 {} {set متغير 3; puts [expr {$متغير + 1}]}
if {[catch {p_296} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_296@@
