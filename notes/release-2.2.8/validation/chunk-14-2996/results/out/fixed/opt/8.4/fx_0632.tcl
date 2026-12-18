# fixture 632: T-brace-nsarr
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a::b(c) 1
if 1 "puts \${a::b}(c)"
puts @@FXEND_632@@
