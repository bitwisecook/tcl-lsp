proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval src {proc p {} {return 1}; namespace export p} ;# D:d1
namespace import ::src::p
rename p p2
mark 1 p; p
mark 2 p2; p2
