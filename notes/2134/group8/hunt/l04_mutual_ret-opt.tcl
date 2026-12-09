proc up {n} {if {$n} {return [string length $n]}; relay 0}
proc relay {n} {up 0}


