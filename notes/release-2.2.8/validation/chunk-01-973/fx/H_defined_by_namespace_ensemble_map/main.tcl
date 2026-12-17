proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval e {proc f {} {return 1}; namespace export f; namespace ensemble create -command ::h -map {go f}}
mark 1 h; h go
rename h {}
mark 2 h; h go
