proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval a {namespace eval b {proc h {} {return 1}}} ;# D:d1
rename ::a::b::h {}
mark 1 ::a::b::h; ::a::b::h
namespace eval a {
    mark 2 b::h; b::h
}
