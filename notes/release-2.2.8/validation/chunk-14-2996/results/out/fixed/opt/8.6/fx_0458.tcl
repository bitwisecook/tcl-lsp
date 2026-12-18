# fixture 458: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a1_b2 3
puts [subst "\$a1_b2"]
puts @@FXEND_458@@
