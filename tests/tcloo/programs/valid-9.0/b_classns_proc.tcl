oo::class create C {initialise {proc helper {x} {return h$x}}; method m {} {helper 1}}
puts [catch {[C new] m}]
