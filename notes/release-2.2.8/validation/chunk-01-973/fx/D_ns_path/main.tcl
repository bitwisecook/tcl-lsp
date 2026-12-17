proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval p {proc h {} {return 1}} ;# D:d1
namespace eval a {namespace path ::p}
namespace eval a {
    mark 1 h; h
}
rename ::p::h {}
namespace eval a {
    mark 2 h; h
}
