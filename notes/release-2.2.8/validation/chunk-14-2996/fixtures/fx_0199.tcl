# fixture 199: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_199 {} {set :a 3; if 1 "puts \$:a"}
p_199
puts @@FXEND_199@@
