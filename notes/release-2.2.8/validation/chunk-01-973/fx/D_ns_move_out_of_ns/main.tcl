proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval n {proc h {} {return 1}} ;# D:d1
rename ::n::h ::h
mark 1 n::h; n::h
mark 2 h; h
mark 3 ::h; ::h
