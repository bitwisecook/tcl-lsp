# fixture 724: NT-glob3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
global g; set g 3
if 1 "puts \$g"
puts @@FXEND_724@@
