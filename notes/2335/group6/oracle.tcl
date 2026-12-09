proc foo {} { set ::g 7 }
set script [lindex $argv 0]
set argv {}
source $script
