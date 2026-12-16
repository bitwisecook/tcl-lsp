namespace eval tool {
    proc work {} { return 1 }
    namespace export wo*
    namespace ensemble create
}
puts [tool work]
