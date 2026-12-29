set g 0
oo::class create C {method m {} {global g; set g 1; return 1}}
proc p {c} {global g; set g 0; if {[$c m] && $g} {puts yes} else {puts no}}
p [C new]
