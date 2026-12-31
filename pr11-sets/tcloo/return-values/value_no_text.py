import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
import renlib;from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
A="namespace eval a {variable field 1}\nproc a::go {} {variable field; return $field}\n"
run="proc put {n v} {upvar 1 $n x; set x $v}\nproc t {} {put k 4; return $k}\n"
W={'use':"proc b_go {field} {run zz $field}\nb_go {set w 1}\n",'uset':"proc b_go {field} {puts [set $field]}\nset zq 7\nproc c_go {} {set zq 1; b_g2 zq}\nproc b_g2 {field} {set r $field; set $r 5}\nc_go\n",'copy':"namespace eval b {variable field 2}\nproc b::go {} {variable field; set saved $field; return $saved}\n",'par':"proc b_go {field} {set saved $field; return $saved}\n",'call':"proc show {x} {return $x}\nproc b_go {field} {show $field}\n"}
for w,t in W.items():
  for r,rt in {'nse':'proc run {ns body} {namespace eval $ns $body}\nrun zz {set q 1}\n','app':'proc run {l} {apply $l 1}\nrun {x {set q $x}}\nproc runn {ns b} {namespace eval $ns $b}\n','none':'','up':run,'glob':'proc g {n} {global $n; set $n 3}\ng zz\n','ev':'proc e {s} {uplevel 1 $s}\ne {set qq 1}\n'}.items():
    add(f'{w}-{r}',A+rt+t+'puts [a::go]\n','field')
main()
