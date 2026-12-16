proc main {} { tool job }
namespace eval tool {
    proc job {} { return w }
    namespace export wo*
    namespace ensemble create
}
puts [main]
