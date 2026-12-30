oo::class create C {method m {} {puts [info frame 0]}}
[C new] m
interp alias {} def {} oo::define C
def {method n {} {puts [info frame 0]}}
[C new] n
