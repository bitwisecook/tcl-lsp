oo::class create C {method k {} {}}
oo::objdefine C forward f list
[C new] nope
