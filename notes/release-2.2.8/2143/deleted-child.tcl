proc Configure {name default d} {
  proc $name {x} [subst -nocommands {return $default}]
}
Configure port 8080 {the port}
rename port {}
puts [port ignored]
