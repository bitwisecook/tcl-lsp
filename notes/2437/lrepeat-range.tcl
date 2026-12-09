foreach c {2147483647 2147483648 4294967295 4294967296 -1 0x7fffffff} {puts "$c [catch {llength [lrepeat $c]} m] [string range $m 0 60]"}
