proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval a {proc h {} {return 1}} ;# D:d1
mark 1 ::a::h; ::a::h
rename ::a::h {}
mark 2 ::a::h; ::a::h
