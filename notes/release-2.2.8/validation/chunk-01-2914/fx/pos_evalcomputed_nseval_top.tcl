set s {set zz 1}
eval $s
namespace eval n {proc Make {args} {return obj}}
set q [n::Make new]
puts $absent
