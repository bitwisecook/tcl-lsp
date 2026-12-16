namespace eval tool {
    proc work {} { return 1 }
    namespace export wo*
    namespace ensemble create
}
proc main {} { namespace eval tool { namespace export * }; tool work }
namespace eval tool { namespace export -clear wo* }
puts [main]
