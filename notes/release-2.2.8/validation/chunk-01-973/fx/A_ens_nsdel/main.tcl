proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval ens {proc f {} {return 1}; namespace export f; namespace ensemble create -command ::h} ;# D:d1
mark 1 h; h f
namespace delete ens
mark 2 h; h f
namespace eval ens {proc f {} {return 1}; namespace export f; namespace ensemble create -command ::h} ;# D:d2
mark 3 h; h f
