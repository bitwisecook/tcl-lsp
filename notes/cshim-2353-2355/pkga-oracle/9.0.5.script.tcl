load /tmp/cshim-pkga-oracle-2353/9.0.5/libpkga.so Pkga
set status [catch {pkga_calc add -3000000000 0} message options]
puts [list $status $message [dict get $options -errorcode]]
