# fixture 67: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_67 {} {set a::b 3; if 1 "puts \$a::b"}
p_67
puts @@FXEND_67@@
