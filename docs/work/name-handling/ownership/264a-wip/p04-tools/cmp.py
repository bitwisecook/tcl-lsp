import re, sys
SC='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p04/'
out=open(SC+sys.argv[1]).read()
failed=re.findall(r'^test (\S+) \.\.\. FAILED$', out, re.M)
base={}
for line in open('/home/user/tcl-lsp/docs/work/name-handling/ownership/registry-test-moves-compiler-tests.tsv').read().splitlines()[3:]:
    t,pkg,f,po,bf=line.split('\t')
    if pkg=='P04':
        flat='_'.join(f[:-3].split('/')[1:])
        base[(flat,t.split('::')[-1])]=(bf=='1',t)
new=[];old=0;unk=[]
for n in failed:
    parts=n.split('::')
    # unit_p04::<flat or scope_tests::child>::...::name
    name=parts[-1]
    mod=parts[1] if len(parts)>1 else ''
    key=None
    for (flat,nm),(bf,t) in base.items():
        if nm==name and (mod==flat or (mod=='scope_tests' and flat.startswith('scope_tests_'+parts[2]) ) ):
            key=(bf,t);break
    if key is None: unk.append(n)
    elif key[0]: old+=1
    else: new.append(n)
print('failed',len(failed),'baseline-also',old,'NEW',len(new),'unknown',len(unk))
for n in new: print('NEW',n)
for n in unk: print('UNK',n)
