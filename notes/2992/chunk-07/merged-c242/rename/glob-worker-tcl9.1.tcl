namespace eval tool {
    proc worker {args} { return 1 }
    namespace export wo*
    namespace ensemble create
}
puts [tool worker]
