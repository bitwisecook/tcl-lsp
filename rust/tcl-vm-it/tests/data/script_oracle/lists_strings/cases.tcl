# Lists, strings, prefix matching and regular expressions, compared with
# tclsh 8.4.20 to 9.1.0. Each case is named after the former tcl-vm unit test
# whose behaviour it observes.

## numeric_sort_integer_and_real
list [lsort -integer {10 9 0x10 -1}] [lsort -real {1.5 1e1 -2 0x10}] [catch {lsort -integer {1 a}} m] $m [catch {lsort -real {1.0 x}} m] $m

## numeric_search_integer_and_real
list [lsearch -integer {10 9 0x10} 16] [lsearch -real {1.0 2.50 3} 2.5] [lsearch -exact -integer {01 1} 1] [lsearch -exact -real {1.0 1} 1] [catch {lsearch -integer {1 2} x} m] $m

## numeric_search_sorted
list [lsearch -sorted -integer {1 5 10} 5] [lsearch -sorted -real {1.0 2.0 3.0} 2] [lsearch -sorted -integer -bisect {1 5 10} 7]

## search_and_sort_by_index
set rows {{{B A} tail0} {{A B} tail1}}
list [lsearch -index {0 0} $rows B] [lsort -index {0 1} $rows] [lsearch -index 1 {{B A} {A B}} B] [lsort -index 0 {{B A} {A B}}] [catch {lsearch -index 2 {{B A}} B} m] $m [catch {lsort -index 5 {{B A}}} m] $m

## search_and_sort_by_end_index
list [lsearch -index end {{B A} {A B}} B] [lsort -index end-1 {{B A} {A B}}] [lsearch -index {} {B A} A] [lsort -index 0 {}]

## search_and_sort_by_stride
list [catch {lsearch -stride 2 {B 1 A 2} B} m] $m [catch {lsort -stride 2 {B 1 A 2}} m] $m [catch {lsort -stride 0 {}} m] $m [catch {lsearch -stride bad {} B} m] $m [catch {lsort -stride 2 {a b c}} m] $m

## string_subcommands_follow_the_release
list [catch {string reverse abc} m] $m [catch {string cat a b} m] $m [catch {string bytelength abc\xff} m] $m

## prefix_error_options_are_checked_before_a_match
list [catch {tcl::prefix match -error -x {a} a} m] $m [tcl::prefix match {a} a] [catch {tcl::prefix match {apple apricot} ap} m] $m

## prefix_numeric_key_and_table
list [tcl::prefix match {5} 5] [tcl::prefix match [list 5] [expr {2 + 3}]] [tcl::prefix all {provide present} pr] [tcl::prefix longest {provide present} pr]

## boolean_regexp_and_glob_keep_the_subject
set s \xff
list [regexp \xff $s] [string match \xff $s] [regexp {a} \xffa] [regexp -inline {.} $s] [catch {regexp ( x} m] $m

## regexp_cache_hit_and_duplicate
set p a
list [regexp $p abc] [regexp $p xyz] [regsub -all $p banana X] [catch {regexp ( a} m] $m

## dict_set_path_creates_updates_and_autovivifies
set d {a 1}
dict set d b 2
dict set d a 9
dict set d c 3
dict set d n x 3
list $d [catch {dict set d a z 1} m] $m

## dict_unset_path_removes_and_is_a_noop_when_absent
set d {a 1 b 2 c {c 2}}
dict unset d a
dict unset d z
dict unset d c c
list $d [catch {dict unset d b x} m] $m

## append_and_concatenation_keep_bytes
set v BASE
append v 1 2 3
set w {}
append w {} {}
list $v [string length $w] [concat a {} b] [string map {\x00 <NUL>} [concat "a\x00" "\xff"]]

## append_to_an_alias
proc p {} {upvar 1 v alias; append alias -alias; append alias $alias}
set v dest
p
set v

## string_cat_with_raw_bytes
list [catch {string cat "A\x00B" \xff} m] [string map {\x00 <NUL>} $m] [catch {string cat} m] $m
