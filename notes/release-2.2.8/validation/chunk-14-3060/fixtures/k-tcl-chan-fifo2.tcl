package require tcl::chan::fifo2
lassign [tcl::chan::fifo2] a b
close $a
close $b
