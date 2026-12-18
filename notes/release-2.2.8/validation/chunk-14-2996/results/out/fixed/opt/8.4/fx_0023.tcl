# fixture 23: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_23 {} {set ::g 3; if 1 "puts \$::g"}
p_23
puts @@FXEND_23@@
