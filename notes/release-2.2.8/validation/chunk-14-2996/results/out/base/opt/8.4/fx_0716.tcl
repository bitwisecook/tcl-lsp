# fixture 716: NT-abs2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::a::b 3
if 1 "puts \$::a::b"
puts @@FXEND_716@@
