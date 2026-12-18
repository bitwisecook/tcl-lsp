# fixture 464: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a::: 3
puts [subst "\$a:::"]
puts @@FXEND_464@@
