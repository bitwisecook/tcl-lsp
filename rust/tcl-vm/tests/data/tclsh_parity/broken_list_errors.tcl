# Errors of a value that does not parse as a list, or as a dict.
proc t {l s} {puts "$l: [catch {uplevel #0 $s} m] <$m> [expr {[info exists ::errorCode]?$::errorCode:{}}]"}
foreach {n bad} [list junk "\{a b\}zz c" open "\{a b" quote "\"a b\"zz" odd "a b c"] {
 set g $bad; t "$n lappend" {lappend g}
 set g $bad; t "$n lappend1" {lappend g x}
 set g $bad; t "$n lappend local" {set c [catch {proc p l {lappend l}; p $g} m]; set m}
 set g $bad; t "$n lsort" {lsort -command $g {b a}}
 if {[info tclversion] > 8.4} {
 set g $bad; t "$n lassign" {lassign $g v}
 foreach {k c} {set {dict set g a 1} set2 {dict set g a b 1} unset {dict unset g a} unset2 {dict unset g a b} incr {dict incr g a} lappend {dict lappend g a 1} append {dict append g a 1} get {dict get $g a} size {dict size $g} keys {dict keys $g} exists {dict exists $g a} replace {dict replace $g a 1} remove {dict remove $g a} merge {dict merge $g {a b}} merge2 {dict merge {a b} $g} update {dict update g a v {}} with {dict with g {}} for {dict for {a b} $g {}} values {dict values $g} info {dict info $g} filter {dict filter $g key a} filter2 {dict filter $g script {a b} {}} map {namespace ensemble create -command ens -map $g}} {
  set g $bad; t "$n dict $k" $c }
 foreach {k c} {inner {set d [dict create a $g]; dict set d a b 1}} {set g $bad; t "$n dict $k" $c}
 }
}
