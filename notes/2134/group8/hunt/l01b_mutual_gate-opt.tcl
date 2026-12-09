proc up {n} {if {$n} {return nonzero}; relay 0}
proc relay {n} {up 0}


