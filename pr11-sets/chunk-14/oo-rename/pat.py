import renlib as L
L.NEW[0]=lambda f,w:[('free','zfresh')]
D='proc work {a} {return w$a}\nproc calc {n {cnt 2}} {expr {$n+$cnt}}\nset cnt 1\n'
for i,x in enumerate(['puts [string match w* [lindex [info procs work] 0]]','foreach p [info procs] {if {[string match w* $p]} {puts [$p 1]}}','puts [regexp {^wo} [lindex [info procs work] 0]]','puts [string match c* [lindex [info vars cnt] 0]]','puts [lsearch -glob [info args calc] c*]','puts [lsearch -glob [info procs] wo*]']): L.add(f'p.{i}',D+x+'\n','work cnt')
L.main()
