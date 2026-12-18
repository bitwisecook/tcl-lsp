# fixture 222: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_222 {} {set a:b 3; eval {puts $a:b}}
p_222
puts @@FXEND_222@@
