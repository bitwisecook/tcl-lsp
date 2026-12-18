# fixture 452: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set متغير 3
puts [subst "\$متغير"]
puts @@FXEND_452@@
