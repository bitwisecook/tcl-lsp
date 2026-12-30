# show.py SERVER VERSION NAME WORD LINE:COL-FILE NEW: the program, its rename and both outputs, as a diff (SEED, N, KIND, NINE as for gen.py)
import sys,gen,renlib as L,pathlib,tempfile,difflib,tcl_probe as T
srv,v,name,word,at,new=sys.argv[1:7];files=L.P[name][0];root=pathlib.Path(tempfile.mkdtemp())
for f,t in files.items():(root/f).write_text(t)
fn,l,c=at.split(':')
with T.LspSession(root,pathlib.Path(srv),60) as s:
    uri=[s.open(root/f,'tcl'+v) for f in files][list(files).index(fn)]
    r=T.op_rename(s,uri,{'line0':int(l)-1,'col0':int(c)-1},new)
a=L.apply(files,r['locations']) if not r.get('error') else print(r['error']) or files
for f in files:print('\n'.join(x for x in difflib.unified_diff(files[f].split('\n'),a[f].split('\n'),f,'after',n=0,lineterm='')))
x,y=L.run(files,v),L.run(a,v);print('OUTPUT','\n'.join(z for z in difflib.unified_diff((x[1]+x[2]).split('\n'),(y[1]+y[2]).split('\n'),n=0,lineterm='')))
if len(sys.argv)>7:print('\n'.join('%2d %s'%(i+1,z) for f in files for i,z in enumerate(files[f].split('\n'))))
