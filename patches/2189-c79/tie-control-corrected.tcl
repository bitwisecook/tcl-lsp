foreach {label first second} {forward 1.0 1.0.0 reverse 1.0.0 1.0} {
  set i [interp create]
  $i eval [list package ifneeded tie $first "set ::picked first:$first; package provide tie $first"]
  $i eval [list package ifneeded tie $second "set ::picked second:$second; package provide tie $second"]
  set versions [$i eval {package versions tie}]
  set query_first [$i eval {package ifneeded tie 1.0}]
  set query_second [$i eval {package ifneeded tie 1.0.0}]
  set selected [$i eval {package require tie}]
  set picked [$i eval {set ::picked}]
  puts [list $label $versions $query_first $query_second $selected $picked]
  interp delete $i
}
