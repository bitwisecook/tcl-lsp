namespace eval tool {
    proc job {} { return 1 }
    namespace export wo*
    namespace ensemble create
}
proc tool::main {} { tool work }
namespace eval tool { namespace export -clear wo* }
puts [tool::main]
