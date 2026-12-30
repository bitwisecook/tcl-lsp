oo::class create C {method m {} {return 1}}
set o [C new]; oo::objdefine $o {private method p {} {return p}; method q {} {my p}}; puts [$o q]
