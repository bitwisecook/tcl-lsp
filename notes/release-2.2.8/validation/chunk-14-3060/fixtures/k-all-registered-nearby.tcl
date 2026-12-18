package require tcl::chan::core
::tcl::chan::core create ::a
::tcl::chan::core create ::b
::a destroy
::b destroy
