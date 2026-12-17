proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
namespace eval a {proc h {} {return 2}} ;# D:d2
rename ::a::h {}
namespace eval a {
    mark 1 h; h
}
mark 2 h; h
