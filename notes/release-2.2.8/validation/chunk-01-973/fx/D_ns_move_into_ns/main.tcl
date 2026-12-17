proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval n {}
proc h {} {return 1} ;# D:d1
rename h ::n::h
mark 1 h; h
mark 2 n::h; n::h
mark 3 ::n::h; ::n::h
