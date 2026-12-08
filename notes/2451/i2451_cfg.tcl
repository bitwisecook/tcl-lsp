proc g {x} { set opt -novariables; set r [subst $opt $x] }
proc f {x} { set opt -novariables; subst $opt $x }
proc p {t} { set opt -novariables; return [subst $opt $t] }
