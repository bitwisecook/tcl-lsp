# fixture 128: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_128 {} {set a::::b 3; puts "[subst "\$a::::b"]"}
if {[catch {p_128} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_128@@
