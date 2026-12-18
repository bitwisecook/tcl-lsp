# fixture 177: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_177 {} {set a:: 3; if 1 "puts \$a::"}
p_177
puts @@FXEND_177@@
