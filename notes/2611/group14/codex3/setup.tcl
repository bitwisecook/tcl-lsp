namespace eval tool { proc work {} { return 1 }; namespace ensemble create }
proc setup {} { namespace eval tool { namespace export work } }
setup
puts [tool work]
