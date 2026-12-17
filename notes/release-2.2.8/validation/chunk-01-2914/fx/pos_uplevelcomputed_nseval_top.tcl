set s {set zz 1}
uplevel #0 $s
namespace eval n {proc Make {args} {return obj}}
set q [n::Make new]
puts $absent
