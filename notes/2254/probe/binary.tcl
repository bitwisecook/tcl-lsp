set buf abcd
binary scan $buf "cI" byte word
puts [::binary format {a4 i} val 1]
