set spelling [list word 123]
puts [list before [string match {value is a list *} [::tcl::unsupported::representation $spelling]]]
info script $spelling
puts [list after [string match {value is a list *} [::tcl::unsupported::representation [info script]]] [info script]]
