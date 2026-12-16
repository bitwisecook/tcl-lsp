namespace eval tool {
    proc job {} { return 1 }
    namespace export wo*
    namespace ensemble create
}
proc reset {} { namespace eval tool { namespace export -clear } }
puts [tool job]
