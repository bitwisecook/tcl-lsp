proc a {x} {if {$x} {return yes}; return no}
proc b {} {a 0}
