oo::class create C {method k {} {}}
oo::objdefine C method f {} {}
[C new] nope
