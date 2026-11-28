#!/usr/bin/env python3
"""batch_place.py LOCS FAILING [EXCLUDE_PREFIX...] : place each module and keep only its failing tests.
Writes placed.tsv: modpath<TAB>srcfile<TAB>inline<TAB>dst"""
import sys,subprocess,re,os
T=os.path.dirname(__file__); S=os.path.dirname(T)
locs=[l.split() for l in open(sys.argv[1]) if l.strip()]
failing=set(l.strip() for l in open(sys.argv[2]))
excl=tuple(sys.argv[3:])
out=open(S+'/placed.tsv','w')
for parts in locs:
    mod=parts[0]
    if excl and mod.startswith(excl): continue
    src=parts[1]; inline=parts[2] if len(parts)>2 else ''
    if '::' in inline: print('skip nested inline',mod); continue
    args=['python3',T+'/place.py',mod,src]+([inline] if inline else [])
    r=subprocess.run(args,capture_output=True,text=True)
    if r.returncode: print('FAIL',mod,r.stderr[-300:]); continue
    dst=r.stdout.strip().split('\n')[-1]
    s=open(dst).read()
    names=[m.group(1) for m in re.finditer(r'#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn (\w+)',s)]
    keep=[n for n in names if mod+'::'+n in failing]
    drop=[n for n in names if n not in keep]
    if drop: subprocess.run(['python3',T+'/rmfn.py',dst]+drop,check=True)
    out.write('\t'.join([mod,src,inline,dst])+'\n')
    print(mod, len(keep), 'kept', len(drop), 'not-registry')
