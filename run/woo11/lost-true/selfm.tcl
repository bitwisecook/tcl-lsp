oo::class create C {method k {} {}}
oo::define C self method f {} {}
[C new] nope
