puts "FXMARK 16_2262__w210-foreach"
proc network_list {} {
  foreach {iface info} [dump] {
    set addr [dict get $info ipv4 addr:]
    lappend result $addr
  }
  return $result
}
