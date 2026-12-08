proc c {x} { set opt -novariables; if {[subst $opt $x] ne ""} { return 1 } }
proc d {x} { set opt -novariables; set r [string length [subst $opt $x]] }
