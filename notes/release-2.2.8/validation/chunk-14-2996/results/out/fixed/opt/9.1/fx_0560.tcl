# fixture 560: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_560 {} {; eval {puts $café,}}
if {[catch {p_560} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_560@@
