proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval e {proc f {} {return 1}; namespace export f; namespace ensemble create} ;# D:d1
mark 1 e; e f
rename ::e::f {}
mark 2 e; e f
