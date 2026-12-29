oo::class create C {constructor {n} {}; method m {} {return 1}}
C create ::objs::one 1
puts [::objs::one m]
