# fixture 608: T-arr-nonasc-idx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a(م) 1
if 1 "puts \$a(م)"
puts @@FXEND_608@@
