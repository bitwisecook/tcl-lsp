# fixture 1: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_1 {} {set x 3; if 1 "puts \$x"}
p_1
puts @@FXEND_1@@
