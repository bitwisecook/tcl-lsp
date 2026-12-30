oo::class create P {method m {} {}}
oo::class create B {variable p; constructor {} {set p [P new]}; method go {} {$p bogus}}
[B new] go
