# fixture 462: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a::b::c 3
puts [subst "\$a::b::c"]
puts @@FXEND_462@@
