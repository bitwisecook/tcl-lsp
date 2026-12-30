# #3074: Background error reports: standalone child errorInfo, handler-error frame, deleted-interp reports, TclVM child bgerror, non-error after codes
   proc bgerror m {puts [list legacy $m]}
   after 0 {return -code error x}
   after 0 {break}
   update
   
