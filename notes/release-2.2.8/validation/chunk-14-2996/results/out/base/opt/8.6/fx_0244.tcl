# fixture 244: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_244 {} {set ::::n::v 3; eval {puts $::::n::v}}
p_244
puts @@FXEND_244@@
