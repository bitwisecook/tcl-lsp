set script [lindex $argv 0]
set opt [lindex $argv 1]
source $script
p $opt
puts [list next [gets stdin]]
