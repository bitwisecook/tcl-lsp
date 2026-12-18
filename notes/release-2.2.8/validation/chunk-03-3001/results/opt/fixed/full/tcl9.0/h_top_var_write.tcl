puts "FXMARK h_top_var_write"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc q {f} {}
set n 1; ns::inc; puts "top $n [set ns::n]"
