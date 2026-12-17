proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
oo::class create Mc {method run {} {
    mark 1 h; h
}}
[Mc new] run
