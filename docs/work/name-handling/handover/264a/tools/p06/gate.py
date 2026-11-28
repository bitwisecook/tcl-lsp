import re,sys,os
G=open('/home/user/tcl-lsp/rust/xtask/src/retired_api_gate.rs').read()
ret_part=G[G.index('const RETIRED: &[RetiredPattern]'):]
ret_part=ret_part[:ret_part.index('\n];')]
RET=re.findall(r'needle: "([^"]+)"',ret_part)
own_part=G[G.index('const OWNED'):]
own_part=own_part[:own_part.index('\n];')]
OWN=[]
for blk in re.findall(r'OwnedPattern\s*\{(.*?)\n\s*\}', own_part, re.S):
    n=re.search(r'needle: "([^"]+)"',blk); o=re.findall(r'"([^"]+)"', blk[blk.index('owners'):])
    if n: OWN.append((n.group(1),o))
def hit(line,needle):
    for m in re.finditer(re.escape(needle),line):
        s,e=m.span()
        lb=needle[0].isalnum() or needle[0]=='_'; tb=needle[-1].isalnum() or needle[-1]=='_'
        if lb and s>0 and (line[s-1].isalnum() or line[s-1]=='_'): continue
        if tb and e<len(line) and (line[e].isalnum() or line[e]=='_'): continue
        return True
    return False
for root in sys.argv[1:]:
  for dp,ds,fs in os.walk(root):
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f)
        for i,l in enumerate(open(p)):
            if l.lstrip().startswith('//'): continue
            for n in RET:
                if hit(l,n): print('RETIRED',p,i+1,n)
            for n,o in OWN:
                if hit(l,n): print('OWNED',p,i+1,n,o)
