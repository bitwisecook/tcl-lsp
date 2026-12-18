# fixture 740: NT-a3-5
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a:::b 3
puts [subst {$a::: b}]
puts @@FXEND_740@@
