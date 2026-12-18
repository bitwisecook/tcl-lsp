# fixture 426: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set x 3
puts [subst "\$x"]
puts @@FXEND_426@@
