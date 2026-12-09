namespace eval tool { proc job {} { return 1 }; namespace export *; namespace ensemble create }
proc unused {} { namespace eval tool { namespace export -clear wo* } }
unused
puts [tool job]
