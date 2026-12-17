set s {set zz 1}
eval $s
namespace eval n {proc Make {args} {return obj}}
proc run {} {
    set q [n::Make new]
    puts $absent
}
run
