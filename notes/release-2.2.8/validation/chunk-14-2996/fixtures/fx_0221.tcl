# fixture 221: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_221 {} {set a:b 3; if 1 "puts \$a:b"}
p_221
puts @@FXEND_221@@
