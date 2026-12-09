namespace eval tool { proc job {} { return 1 }; namespace ensemble create }
proc setup {} { namespace eval tool { namespace export job } }
setup
puts [tool job]
