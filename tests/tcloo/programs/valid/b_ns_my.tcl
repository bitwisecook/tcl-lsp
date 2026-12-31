oo::class create C {method P {} {return p}; export P}
set c [C new]; puts [[info object namespace $c]::my P]
