# fixture 742: NT-a3-6
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a:::b 3; set a::b 4
if 1 "puts \$a:::b; puts \$a::b"
puts @@FXEND_742@@
