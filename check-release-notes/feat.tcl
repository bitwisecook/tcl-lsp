foreach {n s} {

search {array set a {x 1}; set i [array startsearch a]; list [array anymore a $i] [array nextelement a $i] [array donesearch a $i]}
bgerr {interp bgerror {} {apply {{m o} {set ::g $m}}}; after 0 {error boo}; vwait ::g; set ::g}
timerate {llength [timerate {set x 1} 5]}
foreachLine {close [open /tmp/r/rn/zz w]; foreachLine l /tmp/r/rn/zz {}; list ok}
writeFile {writeFile /tmp/r/rn/zz hi; readFile /tmp/r/rn/zz}
classmethod {oo::class create C {classmethod f {} {return cm}}; C f}
init {oo::class create D {initialise {variable q 5}; method m {} {classvariable q; return $q}}; [D new] m}
singleton {oo::singleton create S {method m {} {return s}}; [S new] m}
abstract {oo::abstract create A {}; catch {A new} m; set m}
private {oo::class create P {private method z {} {return pz}; method y {} {my z}}; [P new] y}
} {puts "$n [catch $s m] [string range $m 0 70]"}
puts [lsort [info commands ::tcl::file::*]]
