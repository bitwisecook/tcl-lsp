proc Configure {name default d} {
  proc $name {x} [subst -nocommands {return $default}]
}
puts [port ignored]
Configure port 8080 {the port}
