# #3481: TclVM miscompile: a nested command splits the word `[cmd]\ y` at the escaped space
proc f args {return [llength $args]:$args}
set q Q
puts [f [string trim a]\ y]
puts [f [string trim a]$q\ y]
puts [f [string trim a]\
 y]
puts [f $q\ y a\ [string trim b] [string trim a]\;z [string trim a]\n]
f [string trim a]\ y
proc g {n acc} {if {!$n} {return $acc}; return [g [incr n -1] [string range $acc 0 end]\ y]}
puts [g 3 x]
