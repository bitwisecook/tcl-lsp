proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
rename h {}
mark 2 h; h
namespace eval src {proc h {} {return 2}; namespace export h} ;# D:d2
if {0} {namespace import ::src::h}
mark 3 h; h
