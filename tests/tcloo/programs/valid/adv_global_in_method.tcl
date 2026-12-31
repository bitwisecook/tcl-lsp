set g 1
oo::class create C {method m {} {set ::g 5}}
set c [C new]; $c m; puts $g
