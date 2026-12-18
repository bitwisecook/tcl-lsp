# fixture 68: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_68 {} {set a::b 3; eval {puts $a::b}}
p_68
puts @@FXEND_68@@
