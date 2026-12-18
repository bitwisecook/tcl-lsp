# fixture 450: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set م 3
puts [subst "\$م"]
puts @@FXEND_450@@
