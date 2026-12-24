### all
proc x {} {return "1 2"}
proc a {} {foreach e "{[string length abc]}" {return $e}}
proc b {} {set q 7; foreach e "{$q}" {return $e}}
proc c {} {set q 7; foreach e "a$q" {return $e}}
proc d {} {set q 7; foreach e {$q} {return $e}}
proc e {} {set q 7; foreach e {{$q}} {return $e}}
proc f {} {foreach e {[x]} {return $e}}
proc g {} {foreach e "a\\ b" {return $e}}
proc h {} {foreach e a\ b {return $e}}
proc i {} {foreach e "a\x20b" {lappend r $e}; return $r}
proc j {} {foreach e {a\x20b} {lappend r $e}; return $r}
proc k {} {set q {}; foreach e "$q" {return $e}; return none}
proc l {} {set q {}; foreach e " $q" {return $e}; return none}
proc m {} {set q {1 2}; foreach e "$q" {lappend r $e}; list $e $r}
proc n {} {set q {1 2}; foreach e "x $q" {lappend r $e}; list $e $r}
proc o {} {set q {1 2}; foreach {e f} "x $q" {lappend r $e $f}; list $e $f $r}
proc p {} {foreach e "\{a" {return $e}}
proc q {} {set k 0; foreach e "$k" {incr k}; return $k$e}
proc r {} {foreach e "[x]" {lappend r $e}; list $e $r}
foreach c {a b c d e f g h i j k l m n o p q r} {puts $c:[catch {$c} m]:$m}
### single
proc a {} {foreach e "{[string length abc]}" {return $e}}
puts [a]
### single-braced
proc d {} {set q 7; foreach e {$q} {return $e}}
puts [d]
### single-mid
proc c {} {set q 7; foreach e "a$q" {return $e}}
puts [c]
### single-esc
proc g {} {foreach e "a\\ b" {return $e}}
puts [g]
