proc fill {out {value 2}} {uplevel 1 [list set $out $value]}
set fixture [lindex $argv 0]
set argv {}
set argc 0
source $fixture
