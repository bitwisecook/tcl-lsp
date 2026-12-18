# fixture 155: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_155 {} {set a: 3; if 1 "puts \$a:"}
p_155
puts @@FXEND_155@@
