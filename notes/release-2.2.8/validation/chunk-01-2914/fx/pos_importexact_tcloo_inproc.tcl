namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::decoy
oo::class create Make {method m {} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
