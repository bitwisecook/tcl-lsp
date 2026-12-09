namespace eval tool { proc work {} { return 1 }; namespace export *; namespace ensemble create }
proc unused {} { namespace eval tool { namespace export -clear wo* } }
unused
puts [tool work]
