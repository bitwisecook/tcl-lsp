catch {package require NoSuchPkgXyz}
namespace eval n {proc Make {args} {return obj}}
set q [n::Make new]
puts $absent
