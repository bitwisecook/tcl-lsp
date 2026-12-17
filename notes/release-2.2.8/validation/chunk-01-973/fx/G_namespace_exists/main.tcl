proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval a {proc h {} {return 1}} ;# D:d1
namespace delete a
if {[namespace exists a]} {
    mark 1 ::a::h; ::a::h
}
