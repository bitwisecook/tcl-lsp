import subprocess,re
T=['lmap i {1 2} [list unset -nocomplain b]','foreach i {1 2} [list unset -nocomplain b]','time [list unset -nocomplain b]','eval [list unset -nocomplain b]','if 1 [list unset -nocomplain b]','catch [list unset -nocomplain b]','lmap i {1 2} {unset -nocomplain b}','catch [list switch $c [list 0 - 1 {list 3}]]','catch [list switch -exact $c [list 0 - 1 {list 3}]]','catch [list switch $c [list 0 {list 3}]]','eval [list switch $c [list 0 {list 3}]]','catch [list switch $c {0 {list 3}}]','catch {switch $c {0 {list 3}}}','catch {switch $c [list 0 {list 3}]}','switch $c [list 0 {list 3}]','switch $c [list 0 [list pq $c]]','lmap i {} [list set b 1]','foreach i {} [list set b 1]','while 0 [list set b 1]','dict for {i j} {} [list set b 1]','catch [list switch $c [list 5 {set b $c}]]','foreach i {1 2} [concat [list set w $c]]','foreach i {1 2} [concat {set w 1}]']
F=[]
for i,t in enumerate(T):
    for w,(p,q) in {'t':('',''),'p':('proc go {c} {\n','}\ngo 0\n')}.items():open(f'c{i:02}{w}.tcl','w').write('proc pq {args} {return $args}\n'+('set c [lindex $argv 0]\n' if w=='t' else '')+p+t+'\nputs $b\n'+q);F.append(f'c{i:02}{w}.tcl')
B=('v227','rust','p7h','p9c','p9d','p9e');R={b:set(re.findall(r'(?m)^(?:\S*/)?(c\d\d[tp])\.tcl:\S+ \w+ +W210 [^\n]*\bb\b',subprocess.run([f'/home/user/bin/tcl-{b}','diag','--enable','W210','--dialect','tcl8.6']+F,capture_output=True,text=True).stdout)) for b in B}
print('file scope / procedure:',*B)
for i,t in enumerate(T):print('   '.join('/'.join('W' if f'c{i:02}{w}' in R[b] else '-' for w in 'tp') for b in B),'  ',t)
