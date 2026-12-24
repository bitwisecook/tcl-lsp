proc Configure {name default} {
  proc $name {x} [subst -nocommands {set z 3; puts \$z; return $default}]
}
Configure foo 7
puts [foo 1]
