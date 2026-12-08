info script parent
interp create child
puts [list before [interp eval child {info script}] [info script]]
puts [list set [interp eval child {info script child-name}] [info script]]
puts [list after [interp eval child {info script}] [info script]]
