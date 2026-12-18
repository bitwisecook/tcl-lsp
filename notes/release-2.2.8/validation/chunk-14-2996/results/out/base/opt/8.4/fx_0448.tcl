# fixture 448: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::::n::v 3
puts [subst "\$::::n::v"]
puts @@FXEND_448@@
