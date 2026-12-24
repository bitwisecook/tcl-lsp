set h [open one.txt w]; puts $h hello; close $h
proc g {} {foreachLine line one.txt {puts $line}}
g
foreachLine line one.txt {puts top$line}
