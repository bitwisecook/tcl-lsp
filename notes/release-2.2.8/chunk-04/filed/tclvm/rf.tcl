puts [info commands readFile]; puts [catch {writeFile z.txt hi; readFile z.txt} m]:$m; puts [catch {foreachLine l z.txt {puts $l}} m]:$m; puts [catch {parray tcl_platform machine} m]
