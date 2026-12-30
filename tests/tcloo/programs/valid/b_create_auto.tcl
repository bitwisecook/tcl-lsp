oo::class create C {method m {} {return 1}}
set o [C create obj[incr n]]; puts [obj1 m][$o m]
