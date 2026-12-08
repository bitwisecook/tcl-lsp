proc f {x} { set opt -novariables; subst $opt $x }
proc g {x} { set opt -novariables; set r [subst $opt $x] }
proc p {t} { set opt -novariables; return [subst $opt $t] }
proc q {t} { set opt -novariables; puts [subst $opt $t] }
proc lit {t} { set r [subst -novariables $t] }
proc par {opt t} { set r [subst $opt $t] }
