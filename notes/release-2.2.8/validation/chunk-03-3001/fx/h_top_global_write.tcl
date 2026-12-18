puts "FXMARK h_top_global_write"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {global n; incr n}
proc q {f} {}
set n 1; ginc; puts "top $n"
