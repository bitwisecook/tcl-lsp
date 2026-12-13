proc Configure {name default d} {
  proc $name {x} [subst -nocommands {return $default}]
}
Configure port 8080 {the port}
puts [port first]
Configure port 9090 {the port again}
puts [port second]
