proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval src {proc p {} {return 1}; namespace export p}
namespace eval dst {namespace import ::src::p} ;# D:d1
mark 1 dst::p; dst::p
rename dst::p dst::q
mark 2 dst::q; dst::q
mark 3 dst::p; dst::p
namespace eval dst {namespace import ::src::p} ;# D:d2
mark 4 dst::p; dst::p
