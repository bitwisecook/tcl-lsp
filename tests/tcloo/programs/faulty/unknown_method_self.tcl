oo::class create C {method a {} {[self] bogus}}
[C new] a
