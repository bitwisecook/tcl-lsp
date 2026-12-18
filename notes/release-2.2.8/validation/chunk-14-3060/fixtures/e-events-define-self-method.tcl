package require tcl::chan::events
oo::define ::tcl::chan::events { method zap {} {} }
::tcl::chan::events create ::z
::z zap
