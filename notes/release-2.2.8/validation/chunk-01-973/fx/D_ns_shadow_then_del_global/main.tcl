proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
namespace eval a {proc h {} {return 2}} ;# D:d2
namespace eval a {
    mark 1 h; h
}
rename ::h {}
namespace eval a {
    mark 2 h; h
}
mark 3 h; h
