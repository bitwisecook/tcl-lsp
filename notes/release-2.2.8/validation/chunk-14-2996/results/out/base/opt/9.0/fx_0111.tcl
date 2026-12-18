# fixture 111: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_111 {} {set a::::b 3; if 1 "puts \$a::::b"}
p_111
puts @@FXEND_111@@
