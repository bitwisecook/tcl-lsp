proc f args {puts [llength $args]:$args}
f 1 \
  [string range abc 0 \
   end]\ y
