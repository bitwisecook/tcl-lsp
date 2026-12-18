# fixture 805: E-dyn-global
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_805 {} {set ::x 1; ; puts $::x}
if {[catch {p_805} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_805@@
