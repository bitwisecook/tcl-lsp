puts "FXMARK h_top_in_nseval"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc q {f} {}
namespace eval ns {set n 1; inc; puts "nseval $n"}
