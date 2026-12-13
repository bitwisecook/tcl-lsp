set bytes [binary format H* c3a9]
set doubled [string repeat $bytes 2]
binary scan $doubled H* out
puts $out
