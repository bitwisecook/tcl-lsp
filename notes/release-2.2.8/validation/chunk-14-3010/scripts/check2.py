import json,os,re,sys
R='results'; M=json.load(open('fixtures2/manifest.json'))
FAM=re.compile(r'^(W210|W211|W220|IRULE4005)$')
def parse(b):
    t=open('%s/diag2-%s.json'%(R,b)).read(); d=json.loads(t[:t.rindex(']')+1])
    return {os.path.basename(e['file'])[:-5]:[(x['code'],x['line'],x['column'],x['message']) for x in e['diagnostics']] for e in d}
D={b:parse(b) for b in('fixed','base')}
def sg(ds,var): return sorted((c,m) for c,l,col,m in ds if FAM.match(c) and var in m)
rows=[]
for k,m in sorted(M.items()):
    if m['form']!='cond': continue
    r={}
    for b in D:
        r[b]=(sg(D[b][k],m['var']),sg(D[b][m['twin']],m['var']))
    ok_f = r['fixed'][0]==r['fixed'][1]; ok_b=r['base'][0]==r['base'][1]
    print('%-34s cond==twin base:%s fixed:%s'%(k,ok_b,ok_f), '' if ok_f else '\n   fixed cond=%s\n   fixed twin=%s\n   base  cond=%s'%([c for c,_ in r['fixed'][0]],[c for c,_ in r['fixed'][1]],[c for c,_ in r['base'][0]]))
