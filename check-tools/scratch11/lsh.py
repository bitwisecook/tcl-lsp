import sys,re
for s,D in ((1,'/tmp/wlistrikwlwb6'),(2,'/tmp/wlistgmyzxwpf')):
    for l in open(f'/home/user/out/check-0b08274b/list-random-{s}.txt'):
        if l.startswith('vs p7h true LOST'):
            for q in l.split()[5:]:
                k,n=q.split(':');n=int(n);t=open(f'{D}/{k}.tcl').read().split('\n');i=next(j for j,x in enumerate(t) if x.startswith('set k 0'))
                print('##',q,'|',' ¦ '.join(x[:110] for x in t[i+1:n] if x))
