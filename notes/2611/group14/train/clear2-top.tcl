namespace eval tool {
    proc work {} { return w }
    namespace export work
    namespace ensemble create
}
puts [tool work]
namespace eval tool { namespace export -clear; namespace export wo* }
