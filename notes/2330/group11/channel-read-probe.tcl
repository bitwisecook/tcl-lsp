set f [open u.txt r]; fconfigure $f -encoding iso8859-1; set b [read $f]; close $f
binary scan [encoding convertto utf-8 $b] H* h; puts "utf8-file-as-latin1 $h"
