puts "FXMARK 17_2262__w210-stmt"
proc network_list {} {
  set l [dump]
  foreach {iface info} $l {
    set addr [dict get $info ipv4 addr:]
    lappend result $addr
  }
  return $result
}
