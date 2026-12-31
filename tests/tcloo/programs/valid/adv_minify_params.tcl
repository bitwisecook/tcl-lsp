oo::class create C {method m {first_arg {second_arg 2}} {return [info args [lindex [self call] 1]]$first_arg}}
puts [catch {[C new] m 1}]; puts [info class definition C m]
