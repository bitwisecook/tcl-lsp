namespace eval tool {
    proc job {} { return w }
    namespace export job
    namespace ensemble create
}
puts [tool job]
namespace eval tool { namespace export -clear; namespace export wo* }
