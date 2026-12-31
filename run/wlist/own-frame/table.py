"""W210 in bodies that have a frame of their own (chunk 02's 20b6e73f80). python3 table.py BUILD...
Each column is given/unset/after: warnings when the body reads only its parameters, a variable nobody sets, and when a later script reads a parameter outside."""
import subprocess,sys,tempfile,pathlib,re
D={'macro':'snit::macro m {n {d 1} args} {BODY}','::macro':'::snit::macro m {n {d 1} args} {BODY}','macro0':'snit::macro m {} {BODY}','lambda@':'set f [lambda@ :: {n {d 1} args} {BODY}]','lambda':'set f [lambda {n {d 1} args} {BODY}]','defstyle':'::report::defstyle s {n {d 1} args} {BODY}',
 'smethod':'snit::method dog bark {n {d 1} args} {BODY}','stmethod':'snit::typemethod dog make {n {d 1} args} {BODY}','intype':'snit::type dog {\n method bark {n {d 1} args} {BODY}\n}','proc':'proc p {n {d 1} args} {BODY}','apply':'apply {{n {d 1} args} {BODY}} 1','oodef':'oo::class create C {}\noo::define C method m {n {d 1} args} {BODY}','computed':'set al {n {d 1} args}\nsnit::macro m $al {BODY}','split':'snit::macro m "n d args" {BODY}','inproc':'proc q {} {snit::macro m {n {d 1} args} {BODY}}','after':'after 5 {BODY}','fileevent':'fileevent stdin readable {BODY}','bind':'bind . <1> {BODY}'}
B={'given':'puts $n$d$args','set':'set zz 1; puts $n$zz','unset':'puts $n; puts $zz','unsetd':'unset d; puts $d'}
H='package require snit\npackage require lambda\npackage require report\npackage require Tk\n'
d=pathlib.Path(tempfile.mkdtemp());F={}
for k,t in D.items():
    for b,s in B.items():F[k,b]=t.replace('BODY',s)
    F[k,'outside']=t.replace('BODY','puts $n')+'\nputs $n'
for (k,b),t in F.items():(d/f'{k.replace(":","_")}.{b}.tcl').write_text(H+t+'\n')
R={}
for v in sys.argv[1:]:
    o=subprocess.run(['/home/user/bin/tcl-'+v,'diag','--dialect','tcl8.6',*map(str,d.glob('*.tcl'))],capture_output=True,text=True).stdout
    for m in re.finditer(r"/([^/]+)\.(\w+)\.tcl:\d+:\d+: \w+ +W210 +Variable '([^']*)'",o):R.setdefault((v,m[1],m[2]),[]).append(m[3])
C=[*B,'outside'];print('%-10s'%'',*[f'{v:26}' for v in sys.argv[1:]]);print('%-10s'%'',*['/'.join(C)[:26].ljust(26) for _ in sys.argv[1:]])
for k in D:print('%-10s'%k,*[' | '.join(','.join(sorted(R.get((v,k.replace(':','_'),b),['-']))) for b in C).ljust(26) for v in sys.argv[1:]])
