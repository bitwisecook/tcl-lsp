proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
oo::class create Rt {method run {} {
    rename h {}
}}
[Rt new] run
mark 2 h; h
