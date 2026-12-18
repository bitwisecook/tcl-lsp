package require tcl::transform::core
oo::define ::tcl::transform::core { method zap {} {} }
::tcl::transform::core create ::z
::z zap
