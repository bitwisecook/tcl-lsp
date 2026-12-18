# fixture 45: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_45 {} {set ::a::b 3; if 1 "puts \$::a::b"}
p_45
puts @@FXEND_45@@
