# fixture 597: P-arr-gl
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_597 {} {set ::g(k) 1; if 1 "puts \$::g(k)"}
if {[catch {p_597} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_597@@
