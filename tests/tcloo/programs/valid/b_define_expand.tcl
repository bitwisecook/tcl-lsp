oo::class create C
set args {method a {} {return 1}}
oo::define C {*}$args
puts [[C new] a]
