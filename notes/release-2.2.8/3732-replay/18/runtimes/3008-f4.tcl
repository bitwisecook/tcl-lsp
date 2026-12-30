proc g {} {puts [info frame -1]}
proc a {} {tailcall g}
a
interp alias {} def {} oo::define C
oo::class create C
def {method m {} {puts [info frame 0]}}
[C new] m
oo::class create Meta {superclass oo::class; constructor {b} {next $b}}
Meta create K {method m {} {puts [info frame 0]}}
[K new] m
