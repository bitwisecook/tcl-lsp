# fixture 430: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::a::b 3
puts [subst "\$::a::b"]
puts @@FXEND_430@@
