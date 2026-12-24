proc p {} {set long 1; if {[info exists ::argv]} "puts \[set long\]"}
p
proc q {} {set long 1; foreach i {1 2} "puts \[set long\]"}
q
proc r {} {set long 1; eval "puts \[set long\]"}
r
proc s {} {set long 1; if 1 "puts \$long"}
s
