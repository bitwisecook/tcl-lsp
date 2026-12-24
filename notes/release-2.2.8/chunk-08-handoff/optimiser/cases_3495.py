C={}
S={'l':'set s [list upvar 1 $nm v]; eval $s','q':'set s "upvar 1 $nm v"; eval $s','x':'set s [list upvar 1 $nm v]; {*}$s','c':'set s "upvar 1 $nm v"; catch $s','i':'set s "upvar 1 $nm v"; if 1 $s','u':'set s "upvar 1 $nm v"; uplevel 0 $s','o':'set c upvar; eval $c 1 $nm v','b':'if {$nm eq "z"} {set s {set z 1}} else {set s [list upvar 1 $nm v]}; eval $s','t':'set a [list upvar 1 $nm v]; set s $a; eval $s','a':'set s "upvar 1"; append s " $nm v"; eval $s','k':'lappend s upvar 1 $nm v; eval $s'}
for k,w in S.items():
    C[f's-{k}-dead']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; set y [bump x]; puts $y}}\np\n'
    C[f's-{k}-fwd']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; set y [bump x]; puts $y$x}}\np\n'
    C[f's-{k}-if']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; if {{[bump x]}} {{puts $x}}}}\np\n'
    C[f's-{k}-stmt']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; bump x; puts $x}}\np\n'
R={'e':'eval $s','c':'catch $s','i':'if 1 $s','u0':'uplevel 0 $s','x':'eval $s; return 1','r':'run0 $s','ea':'eval $s a'}
for k,w in R.items():
    pre='proc run0 {s} {eval $s}\n' if k=='r' else ''
    lv=2 if k=='r' else 1
    C[f'r-{k}-read']=f'{pre}proc run {{s}} {{{w}}}\nproc q {{}} {{set x 9; run {{upvar {lv} x v; puts $v}}}}\nq\n' if k!='ea' else f'proc run {{s}} {{{w}}}\nproc q {{}} {{set x 9; run {{upvar 1 x v; puts $v; list}}}}\nq\n'
    C[f'r-{k}-wr']=f'{pre}proc run {{s}} {{{w}}}\nproc q {{}} {{set x 9; run {{upvar {lv} x v; set v 7}}; puts $x}}\nq\n' if k!='ea' else f'proc run {{s}} {{{w}}}\nproc q {{}} {{set x 9; run {{upvar 1 x v; set v 7; list}}; puts $x}}\nq\n'
for k,w in {'h':'set c upvar; $c 1 $nm v','he':'set s [list upvar 1 $nm v]; set r [{*}$s]'}.items():
    C[f's-{k}-dead']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; set y [bump x]; puts $y}}\np\n'
