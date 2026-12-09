proc main {} { tool work }
namespace eval tool {
    proc work {} { return w }
    namespace export wo*
    namespace ensemble create
}
puts [main]
