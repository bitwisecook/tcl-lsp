# fixture 2: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_2 {} {set x 3; eval {puts $x}}
p_2
puts @@FXEND_2@@
