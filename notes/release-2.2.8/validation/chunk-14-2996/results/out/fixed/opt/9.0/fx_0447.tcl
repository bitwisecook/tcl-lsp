# fixture 447: T-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::::n::v 3
if 1 "puts \$::::n::v"
puts @@FXEND_447@@
