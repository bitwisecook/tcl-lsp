# fixture 337: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_337 {} {set 変数 3; catch {puts $変数} r; puts "r=$r"}
if {[catch {p_337} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_337@@
