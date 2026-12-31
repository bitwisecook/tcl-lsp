import glob,re
O='/home/user/out/check-c9c6c317/';n=c=0
for ref in('p7h','p9d'):
    n=c=0;rest=[]
    for f in sorted(glob.glob(O+'list-forms-*.txt')):
        s=open(f).read();m=re.match(r'(\S+) (\S+)',s)
        if not m:continue
        l=re.search(rf'(?m)^vs {ref} true LOST (\d+)(.*)$',s)
        if not l:continue
        n+=int(l[1])
        for q in l[2].split():
            k,ln=q.split(':');b=open(f'{m[2]}/{k}.tcl').read().split('\n')[13:int(ln)]
            t='\n'.join(b)
            if re.search(r'\$x[abd]|(eval|catch|if \S+|time|\]) \$s\b|\[concat|\[linsert|\$l\b|uplevel 0 \$|\{\*\}',t):c+=1
            else:rest.append((f[-6:-4],q,t))
        
    print('=====',ref,'lost',n,'after a computed script',c,'rest shown',len(rest))
    for r in rest[:14]:print('##',*r[:2]);print('\n'.join(x[:170] for x in r[2].split('\n') if not x.startswith(('global xa','set k 0; '))))
