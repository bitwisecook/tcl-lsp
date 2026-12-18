# fixture 133: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_133 {} {set ::a:::b 3; if 1 "puts \$::a:::b"}
p_133
puts @@FXEND_133@@
