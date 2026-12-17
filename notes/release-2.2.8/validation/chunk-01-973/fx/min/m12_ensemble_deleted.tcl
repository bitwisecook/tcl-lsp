namespace eval ens {proc f {} {return 1}; namespace export f; namespace ensemble create -command ::h}
rename h {}
h f
