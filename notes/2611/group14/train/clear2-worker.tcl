namespace eval tool {
    proc worker {} { return w }
    namespace export worker
    namespace ensemble create
}
proc main {} { tool worker }
namespace eval tool { namespace export -clear; namespace export wo* }
puts [main]
