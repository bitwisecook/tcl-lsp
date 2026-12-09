proc a {n} {b 0}
proc b {n} {c 0}
proc c {n} {if {$n} {return c-nonzero}; a 0}
