namespace eval tool {
    proc work {args} { return 1 }
    namespace export work
    namespace ensemble create
}
puts [tool work]
