# fixture 720: NT-glob1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set ::g 3
if 1 "puts \$::g"
puts @@FXEND_720@@
