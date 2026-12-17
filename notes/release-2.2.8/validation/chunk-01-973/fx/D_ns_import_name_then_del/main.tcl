proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval src {proc p {} {return 1}; namespace export p} ;# D:d1
namespace import src::p
mark 1 p; p
rename p {}
mark 2 p; p
