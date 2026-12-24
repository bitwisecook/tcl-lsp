proc f args {puts [llength $args]:$args}
f [string range abc 0 \
 end]y
