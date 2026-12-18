# fixture 156: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_156 {} {set a: 3; eval {puts $a:}}
p_156
puts @@FXEND_156@@
