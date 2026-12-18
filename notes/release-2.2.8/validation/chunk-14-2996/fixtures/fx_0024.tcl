# fixture 24: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_24 {} {set ::g 3; eval {puts $::g}}
p_24
puts @@FXEND_24@@
