oo::class create C {variable n; constructor {} {trace add variable [my varname n] write [list [self] cb]}; method cb args {puts "w$n"}; method r {} {set n 1; set n 2; return}}
[C new] r
