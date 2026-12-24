proc f args {return [llength $args]:$args}
set q Q
puts [f [string trim a]\ y]
puts [f [string trim a]\n]
puts [f $q\ y]
puts [f ${q}\;z]
puts [f [string trim a]\;z]
puts [f [string trim a]$q\ y]
puts [f a\ [string trim b]]
puts [f [string trim a]\
 y]
