# fixture 454: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set café 3
puts [subst "\$café"]
puts @@FXEND_454@@
