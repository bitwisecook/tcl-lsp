proc Configure {name default d} {
  proc $name {x} [subst -nocommands {return $default}]
}
Configure port 8080 {the port}
puts [port ignored]
puts [nosuch 1]
