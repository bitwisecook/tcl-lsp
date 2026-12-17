proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval a {proc h {} {return 1}} ;# D:d1
namespace eval a {
    rename ::a::h {}
}
namespace eval a {
    mark 1 h; h
}
