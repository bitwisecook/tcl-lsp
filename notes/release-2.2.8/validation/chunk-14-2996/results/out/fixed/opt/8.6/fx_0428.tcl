# fixture 428: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::g 3
puts [subst "\$::g"]
puts @@FXEND_428@@
