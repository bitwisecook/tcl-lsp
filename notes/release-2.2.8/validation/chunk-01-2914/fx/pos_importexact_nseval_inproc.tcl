namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::decoy
namespace eval n {proc Make {args} {return obj}}
proc run {} {
    set q [n::Make new]
    puts $absent
}
run
