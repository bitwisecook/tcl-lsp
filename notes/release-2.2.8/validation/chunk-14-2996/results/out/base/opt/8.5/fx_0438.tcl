# fixture 438: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::a:::b 3
puts [subst "\$::a:::b"]
puts @@FXEND_438@@
