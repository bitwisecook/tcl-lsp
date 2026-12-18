# fixture 89: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_89 {} {set a:::b 3; if 1 "puts \$a:::b"}
p_89
puts @@FXEND_89@@
