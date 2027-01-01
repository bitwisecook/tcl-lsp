oo::class create C {constructor {f} {if {$f} {return -code error bad}}}
puts [catch {C new 1}]; C new 0
