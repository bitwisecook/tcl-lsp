# fixture 178: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_178 {} {set a:: 3; eval {puts $a::}}
p_178
puts @@FXEND_178@@
