namespace eval tool {
    proc job {args} { return 1 }
    namespace export job
    namespace ensemble create
}
puts [tool job]
