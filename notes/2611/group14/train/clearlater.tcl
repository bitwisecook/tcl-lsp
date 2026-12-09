proc main {} { tool work }
namespace eval tool {
    proc work {} { return w }
    namespace export work
    namespace ensemble create
}
namespace eval tool { namespace export -clear; namespace export wo* }
puts [main]
