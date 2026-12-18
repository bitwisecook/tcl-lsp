# fixture 351: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_351 {} {set 変数 3; if 1 {puts $変数}}
if {[catch {p_351} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_351@@
