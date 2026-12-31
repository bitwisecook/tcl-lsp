oo::class create C {method k {} {}}
oo::class create D {method k {} {}}
oo::objdefine D method f {} {}
[C new] nope
