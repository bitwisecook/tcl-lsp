package require tcl::chan::core
oo::define ::tcl::chan::core { method zap {} {} }
::tcl::chan::core create ::z
::z zap
