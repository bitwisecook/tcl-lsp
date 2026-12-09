proc main {} { tool job }
namespace eval tool {
    proc job {} { return w }
    namespace export job
    namespace ensemble create
}
namespace eval tool { namespace export -clear; namespace export wo* }
puts [main]
